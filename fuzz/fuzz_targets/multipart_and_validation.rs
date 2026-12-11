#![no_main]

use laravel_rust_telegram_core::{
    BotToken, Endpoint, MultipartPart, encode_multipart, is_valid_file_id, is_valid_url,
    validate_method_name,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);

    let _ = Endpoint::parse(&text);
    let _ = BotToken::new(text.as_ref());
    let _ = validate_method_name(&text);
    let _ = is_valid_file_id(&text);
    let _ = is_valid_url(&text);

    let part = MultipartPart::bytes(text.as_ref(), data.to_vec(), Some(text.into_owned()));
    let (ct, body) = encode_multipart(&[part]);
    assert!(ct.starts_with("multipart/form-data; boundary="));
    assert!(!body.is_empty());
});
