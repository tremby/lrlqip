use wasm_bindgen::prelude::*;

/// The version of the encoder.
#[wasm_bindgen]
pub fn version() -> String {
	lrlqip::VERSION.into()
}

/// Encode the bytes of an image file.
/// Returns `undefined` if it has transparency and no background is given.
#[wasm_bindgen]
pub fn encode(bytes: &[u8], background: Option<String>) -> Result<Option<i32>, JsError> {
	let background = background
		.map(|s| lrlqip::parse_color(&s).ok_or_else(|| JsError::new("invalid background colour")))
		.transpose()?;
	match lrlqip::encode_bytes(bytes, background) {
		Ok(encoded) => Ok(Some(encoded.value)),
		Err(lrlqip::Error::Transparent) => Ok(None),
		Err(e) => Err(e.into()),
	}
}
