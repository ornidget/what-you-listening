//! Leitura da capa publicada pelo player. Os bytes são entregues como vieram,
//! sem recodificação. O tipo é confirmado pelos bytes, não pelo que a fonte diz.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use windows::core::Result as WinResult;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as Props;
use windows::Storage::Streams::DataReader;

use crate::media::model::Artwork;

/// Limite de tamanho para uma capa.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

pub fn read(props: &Props) -> Option<Artwork> {
    match try_read(props) {
        Ok(Some(bytes)) => {
            let Some(mime_type) = crate::media::sniff_image(&bytes) else {
                log::debug!("capa ignorada: formato não reconhecido");
                return None;
            };
            let mut h = DefaultHasher::new();
            bytes.hash(&mut h);
            Some(Artwork::Bytes { bytes: bytes.into(), mime_type, etag: format!("{:016x}", h.finish()) })
        }
        Ok(None) => None,
        Err(err) => {
            log::debug!("capa indisponível: {err}");
            None
        }
    }
}

fn try_read(props: &Props) -> WinResult<Option<Vec<u8>>> {
    // Sem capa, o WinRT devolve referência nula (erro): tratado como ausência.
    let Ok(reference) = props.Thumbnail() else { return Ok(None) };
    let stream = reference.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size == 0 || size > MAX_BYTES {
        return Ok(None);
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    let loaded = reader.LoadAsync(size as u32)?.join()? as usize;
    let mut bytes = vec![0u8; loaded];
    reader.ReadBytes(&mut bytes)?;
    Ok(Some(bytes))
}
