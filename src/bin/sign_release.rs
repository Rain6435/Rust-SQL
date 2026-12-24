//! CI-only tool: signs a file with the release signing key and writes a base64 signature.
//!
//! Usage: `sign-release <file-to-sign> <signature-output-path>`. Reads the 32-byte Ed25519
//! private key seed, standard-base64 encoded, from the `RELEASE_ED25519_PRIVATE_KEY_B64`
//! environment variable. Only built with `--features signing`, and only run by
//! `.github/workflows/release.yml`'s `publish-release` job; never shipped to end users.

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signer, SigningKey};
use std::env;
use std::fs;
use std::process::ExitCode;

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let input_path = args
        .next()
        .ok_or_else(|| "usage: sign-release <file-to-sign> <signature-output-path>".to_string())?;
    let output_path = args
        .next()
        .ok_or_else(|| "usage: sign-release <file-to-sign> <signature-output-path>".to_string())?;

    let key_b64 = env::var("RELEASE_ED25519_PRIVATE_KEY_B64")
        .map_err(|_| "RELEASE_ED25519_PRIVATE_KEY_B64 is not set".to_string())?;
    let seed: [u8; 32] = STANDARD
        .decode(key_b64.trim())
        .map_err(|e| format!("Invalid RELEASE_ED25519_PRIVATE_KEY_B64: {e}"))?
        .try_into()
        .map_err(|_| "RELEASE_ED25519_PRIVATE_KEY_B64 must decode to 32 bytes".to_string())?;
    let signing_key = SigningKey::from_bytes(&seed);

    let data = fs::read(&input_path).map_err(|e| format!("Failed to read {input_path}: {e}"))?;
    let signature = signing_key.sign(&data);
    let sig_b64 = STANDARD.encode(signature.to_bytes());

    fs::write(&output_path, sig_b64).map_err(|e| format!("Failed to write {output_path}: {e}"))?;
    println!("Signed {input_path} -> {output_path}");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
