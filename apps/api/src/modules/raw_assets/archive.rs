use std::{io::Read, path::Path};
pub fn is_zip_download(path: &Path) -> Result<bool, String> {
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut signature = [0_u8; 4];
    match file.read_exact(&mut signature) {
        Ok(()) => Ok(matches!(
            signature,
            [b'P', b'K', 3, 4] | [b'P', b'K', 5, 6] | [b'P', b'K', 7, 8]
        )),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}
