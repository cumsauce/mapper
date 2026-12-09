//! The joining side: requests to the host and the replica it keeps.

use super::*;

impl Guest {
    pub(super) async fn get_connection(&self) -> Result<Connection, String> {
        let mut cached = self.connection.lock().await;
        if let Some(connection) = cached.as_ref() {
            if connection.close_reason().is_none() {
                return Ok(connection.clone());
            }
        }
        let connection = self
            .endpoint
            .connect(self.invite.endpoint.clone(), ALPN)
            .await
            .map_err(display)?;
        match call(
            &connection,
            &Request::Join {
                secret: self.invite.secret,
                name: self.name.clone(),
            },
        )
        .await?
        {
            Response::Joined { actor } => {
                *self.actor.lock().map_err(display)? = Some(actor);
                *cached = Some(connection.clone());
                Ok(connection)
            }
            _ => Err("Host did not acknowledge join".into()),
        }
    }

    pub(super) async fn request(&self, request: Request) -> Result<Response, String> {
        tokio::time::timeout(RPC_TIMEOUT, async {
            let connection = self.get_connection().await?;
            call(&connection, &request).await
        })
        .await
        .map_err(|_| "Mapper host timed out".to_string())?
    }

    pub(super) fn edit(self: &Arc<Self>, edit: RemoteEdit) -> Result<RemoteResponse, String> {
        let cursor = self.cursor.lock().map_err(display)?.clone();
        let doc = cursor
            .document
            .ok_or("Waiting for the first workspace sync")?;
        self.post_edit(doc, cursor.heads, Uuid::new_v4(), edit)
            .map(|receipt| receipt.result)
    }

    pub(super) fn post_edit(
        self: &Arc<Self>,
        doc: u64,
        heads: Vec<String>,
        operation: Uuid,
        edit: RemoteEdit,
    ) -> Result<EditReceipt, String> {
        if !self.connected.load(std::sync::atomic::Ordering::Acquire) {
            return Err(
                "Not connected. The last synced scene remains available to inspect.".into(),
            );
        }
        let (send, recv) = mpsc::sync_channel(1);
        let client = self.clone();
        self.runtime.spawn(async move {
            let request = Request::Edit {
                doc,
                heads,
                operation,
                edit,
            };
            let attempt = || {
                tokio::time::timeout(RPC_TIMEOUT, async {
                    let connection = client.get_connection().await?;
                    call_response(&connection, &request).await
                })
            };
            let flatten =
                |result: Result<Result<Response, String>, tokio::time::error::Elapsed>| {
                    result
                        .map_err(|_| "Mapper edit reply timed out".to_string())
                        .and_then(|result| result)
                };
            let mut response = flatten(attempt().await);
            if response.is_err() {
                client.connection.lock().await.take();
                response = flatten(attempt().await);
            }
            let _ = send.send(match response {
                Ok(Response::Edited(result)) => Ok(result),
                Ok(Response::Error(error)) | Err(error) => Err(error),
                Ok(_) => Err("Unexpected Mapper edit response".into()),
            });
        });
        recv.recv_timeout(RPC_TIMEOUT * 2 + Duration::from_millis(500))
            .map_err(display)?
    }

    pub(super) async fn sync(
        &self,
        workspace: &SharedWorkspace,
        cache: &Path,
        last_asset_scan: &mut Option<std::time::Instant>,
    ) -> Result<(), String> {
        let presence = self.presence.lock().map_err(display)?.clone();
        let cursor = self.cursor.lock().map_err(display)?.clone();
        let peer_request = self.request(Request::Publish(presence));
        let doc_request = self.request(Request::State {
            doc: cursor.document,
            heads: cursor.heads,
        });
        let (peers, document) = tokio::join!(peer_request, doc_request);
        if let Response::Presence(peers) = peers? {
            *self.participants.lock().map_err(display)? = peers;
        }
        let Response::State {
            doc,
            heads,
            bytes,
            incremental,
            proposals,
        } = document?
        else {
            return Err("Unexpected workspace response".into());
        };
        if bytes.is_some()
            || last_asset_scan.is_none_or(|time| time.elapsed() >= Duration::from_secs(5))
        {
            self.sync_assets(doc, cache).await?;
            *last_asset_scan = Some(std::time::Instant::now());
        }
        {
            let mut workspace = workspace.lock().map_err(display)?;
            if let Some(bytes) = bytes {
                if incremental {
                    if let Err(error) = workspace.install_remote_delta(doc, &bytes) {
                        *self.cursor.lock().map_err(display)? = ReplicaCursor::default();
                        return Err(error);
                    }
                } else {
                    workspace.install_remote(doc, &bytes, Some(cache.join("shared.map")))?;
                }
            }
            workspace.install_remote_proposals(proposals);
            *self.cursor.lock().map_err(display)? = ReplicaCursor {
                document: Some(doc),
                heads,
            };
        }
        Ok(())
    }

    #[cfg(feature = "desktop")]
    pub(super) async fn upload(&self, doc: u64, path: &Path) -> Result<PathBuf, String> {
        use std::io::{Read, Seek, SeekFrom};
        let (total, digest) = fingerprint(path)?;
        validate_glb(path, total)?;
        let mut file = fs::File::open(path).map_err(display)?;
        let mut offset = 0;
        while offset < total {
            file.seek(SeekFrom::Start(offset)).map_err(display)?;
            let size = (total - offset).min(ASSET_CHUNK as u64) as usize;
            let mut bytes = vec![0; size];
            file.read_exact(&mut bytes).map_err(display)?;
            match self
                .request(Request::UploadChunk {
                    doc,
                    digest: digest.clone(),
                    total,
                    offset,
                    bytes,
                })
                .await?
            {
                Response::Upload {
                    path: Some(path), ..
                } if relative_glb(&path) => return Ok(path),
                Response::Upload {
                    received,
                    path: None,
                } if received > offset && received < total => {
                    offset = received;
                }
                _ => return Err("Host did not finish receiving the GLB".into()),
            }
        }
        Err("No GLB uploaded".into())
    }

    pub(super) async fn sync_assets(&self, doc: u64, cache: &Path) -> Result<(), String> {
        let Response::AssetIndex(assets) = self.request(Request::AssetIndex { doc }).await? else {
            return Err("Unexpected asset manifest".into());
        };
        for asset in assets {
            if !relative_glb(&asset.path) || asset.bytes > ASSET_LIMIT {
                return Err("Host advertised an invalid shared asset".into());
            }
            let known =
                self.upload_cache.lock().map_err(display)?.get(&asset.path) == Some(&asset.digest);
            if known && cache.join(&asset.path).is_file() {
                continue;
            }
            let dest = cache.join(&asset.path);
            let parent = dest.parent().ok_or("Invalid asset destination")?;
            fs::create_dir_all(parent).map_err(display)?;
            if !fs::canonicalize(parent)
                .map_err(display)?
                .starts_with(fs::canonicalize(cache).map_err(display)?)
            {
                return Err("Asset destination escaped the cache".into());
            }
            let temp = parent.join(format!(".mapper-download-{}", Uuid::new_v4()));
            let write = async {
                use std::io::Write;
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temp)
                    .map_err(display)?;
                let mut offset = 0;
                let mut digest = Sha256::new();
                while offset < asset.bytes {
                    let Response::AssetChunk(bytes) = self
                        .request(Request::AssetChunk {
                            doc,
                            path: asset.path.clone(),
                            offset,
                        })
                        .await?
                    else {
                        return Err("Unexpected asset chunk".into());
                    };
                    if bytes.is_empty()
                        || bytes.len() > ASSET_CHUNK
                        || offset + bytes.len() as u64 > asset.bytes
                    {
                        return Err("Asset changed while it was being synchronized".into());
                    }
                    file.write_all(&bytes).map_err(display)?;
                    digest.update(&bytes);
                    offset += bytes.len() as u64;
                }
                if hex_digest(digest) != asset.digest {
                    return Err("Asset hash changed during synchronization".into());
                }
                file.sync_all().map_err(display)?;
                fs::rename(&temp, &dest).map_err(display)?;
                Ok::<_, String>(())
            }
            .await;
            if write.is_err() {
                let _ = fs::remove_file(&temp);
            }
            write?;
            self.upload_cache
                .lock()
                .map_err(display)?
                .insert(asset.path, asset.digest);
            self.asset_generation
                .fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        Ok(())
    }
}
