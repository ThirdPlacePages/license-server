//! Streamed resource encryption and decryption against OpenSSL vectors, with
//! malformed resources, PKCS#7 output, bounded memory and arbitrary input.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::cell::RefCell;
use std::io::{ErrorKind, Read, Write};
use std::rc::Rc;

use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
use lcp_crypto::error::CryptoError;
use lcp_crypto::resource::{ResourceDecryptor, ResourceEncryptor, encrypted_resource_len};
use lcp_crypto::secret::ContentKey;
use proptest::prelude::*;

fn bytes(hex_text: &str) -> Vec<u8> {
    hex::decode(hex_text).unwrap()
}

/// The throwaway key and IV of the OpenSSL vectors (`tests/fixtures/README.md`).
const OPENSSL_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const OPENSSL_IV: &str = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";

/// (f): the 1000-byte plaintext, encrypted with PKCS#7 pad bytes.
const OPENSSL_F: [&str; 32] = [
    "8b375cd8d56d711564ffc9c1d742a5e2b4dd3be3f9653f76e384c629a4e92fee",
    "a5d6fd6f049fc639d26aa2bb51f1888c4f52f7bbeb49803d527bb99b266a15c9",
    "66331d1a54fce6b3846812c45d6b474fc95fd3b1be44a73cdbe37786cc639b00",
    "5250217558b606b294a27abf38b514d0b1bc21ef573bd658e25579a885379529",
    "a296990e2629d8e33a72ecda27e7267c18321674c5fb73f6975e455f51edf0eb",
    "e312e6953cfd13a60c379d26023ca5798abdc92aeb9a7539a16a651fa4be42dc",
    "c7670d2ef48914b8beb19181b2635548c415f63874d8f38eab313ed1504b8b6d",
    "0bc382bd995b93f94e92bc8af1806fd934e4ef7e5dc765a2271bd7b996faefc5",
    "b134926c99c763afccf718e6f462677751b0da45cbae661a436b89db11259c68",
    "05041dbf087abd0f3e644a542c4c1e999111373ca14ced4955d4aba1bc1f58d5",
    "bede03be44a29de92a81be13cd0c7bd5a1e0a8234da2144ccd1df1c4d3d366d9",
    "dbacf71fd3745c514de4d00aca44a84237ecb94c7472fbeae45d24ccb6b95c07",
    "4348e70ce85376d22131dc5c269d8116c25febbc934beb6276e7e11c5d188b61",
    "fd6b050cf55476fa06ed1ed2749a3ffdb2fe3e49de9f281e874c633fb9747125",
    "7fe53b2aa64bfa7ee04eff6dd5595509f81d4c14e6d6070778a6f887ddc90249",
    "fefff72aa1dbb8561e9e34fb671a5c952efa1e99f5cc734d11ff11cd79351045",
    "b28ad980d9e6f1f85781fa516b3579de759d1d397541eda68b74cc329d1bcac3",
    "cf9dc023added0e96e93648c182eba0e52f115618b2a27c2efdb67ac6f2fdd6e",
    "b7c0e5841c03acfc4aa757dcabfd33d6e44caa17880d1b313cbef49e308da5f4",
    "272bc7561cda4de558a0b267c28574b77bf7eed1a31de6872f86a39ed59147c1",
    "17973e2db636a03b3f2023640a1d89286d4fc1338c66c9ced1112d009b05a74d",
    "ebf90d5df83d031925d5d31923ea8649041604668bcd269a10f2d8d628b27409",
    "f06c72b56623bb71215eaa07916f2d3d2d654fdbe54e02474542403769c5085c",
    "f32df559fc09263c85f44e032eedba95c0df13ec06cec0a77a2bde203b68c233",
    "ce024b08a5cc8ada39e4e9ec781565408881275a3f9f4802e5a5c6b2cd4be161",
    "caf3d2ba8c08a02600ba2fc11fe4f08c9b48b90f70725a88954c49c7cb3e1375",
    "cd5024ea8ec6c32f5ec0a0ed5ecbf4f752846cdf0da1a17fee432e89f7401e66",
    "6bfa57be30735a7ad211f9397dfc8e43faf4956a0bd39047e3eb57921a446304",
    "910f98bd0cd3799fdfc806f9f0454df56b9abea71de7644a43051fd8370b7dc1",
    "7c63044f61845b116a3c5ee59a7a7f084eded5e092532ef88f9f41a4986473c5",
    "fe2aff5056a6565a7876f60744b22c53e6d0be5d0f5b82871f75f1402232c6aa",
    "d9a105ae0c58c0b701e88034136eab71",
];

/// (g): the last block of the same plaintext followed by 7 random pad bytes
/// and `08`, `-nopad`; the blocks before it are those of (f).
const OPENSSL_G_LAST: &str = "223d8569fb99db3760f6aa2b8767b64f";

/// (d) of section 01: one block whose last decrypted byte is `00`, and one
/// whose last byte is `11`.
const OPENSSL_D_00: &str = "1066399cdfe036b87e3d5e08426f39f4";
const OPENSSL_D_11: &str = "ddeb6c5afe350c58b94e98aa1d8bf7dc";

fn openssl_key() -> ContentKey {
    ContentKey::from_slice(&bytes(OPENSSL_KEY)).unwrap()
}

/// `yes 'LCP resource test vector, line of text.' | head -c 1000`.
fn plaintext() -> Vec<u8> {
    b"LCP resource test vector, line of text.\n"
        .iter()
        .copied()
        .cycle()
        .take(1000)
        .collect()
}

fn resource_f() -> Vec<u8> {
    let mut resource = bytes(OPENSSL_IV);
    resource.extend(bytes(&OPENSSL_F.concat()));
    resource
}

fn resource_g() -> Vec<u8> {
    let mut resource = resource_f();
    resource.truncate(resource.len() - 16);
    resource.extend(bytes(OPENSSL_G_LAST));
    resource
}

fn read_with_buffer(resource: &[u8], size: usize) -> std::io::Result<Vec<u8>> {
    let mut decryptor = ResourceDecryptor::new(&openssl_key(), resource);
    let mut out = Vec::new();
    let mut buf = vec![0u8; size];
    loop {
        let n = decryptor.read(&mut buf)?;
        if n == 0 {
            return Ok(out);
        }
        out.extend_from_slice(&buf[..n]);
    }
}

fn crypto_error(error: &std::io::Error) -> &CryptoError {
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    error
        .get_ref()
        .and_then(|e| e.downcast_ref::<CryptoError>())
        .unwrap()
}

#[test]
fn decrypts_openssl_resources() {
    for resource in [resource_f(), resource_g()] {
        assert_eq!(resource.len(), 16 + 1008);
        for size in [1, 5, 4096] {
            assert_eq!(read_with_buffer(&resource, size).unwrap(), plaintext());
        }
    }
}

fn malformed_resources() -> [Vec<u8>; 4] {
    [
        bytes(OPENSSL_IV),
        resource_f()[..31].to_vec(),
        resource_f()[..1000 + 16 + 5].to_vec(),
        Vec::new(),
    ]
}

#[test]
fn refuses_bad_resources() {
    for resource in malformed_resources() {
        let error = read_with_buffer(&resource, 4096).unwrap_err();
        assert!(matches!(
            crypto_error(&error),
            CryptoError::MalformedCiphertext
        ));
    }
    for block in [OPENSSL_D_00, OPENSSL_D_11] {
        let mut resource = bytes(OPENSSL_IV);
        resource.extend(bytes(block));
        let error = read_with_buffer(&resource, 4096).unwrap_err();
        assert!(matches!(crypto_error(&error), CryptoError::InvalidPadding));
    }
}

fn encrypt(key: &ContentKey, plaintext: &[u8]) -> Vec<u8> {
    let mut encryptor = ResourceEncryptor::new(key, Vec::new()).unwrap();
    encryptor.write_all(plaintext).unwrap();
    encryptor.finish().unwrap()
}

fn independent_decrypt(key: &ContentKey, resource: &[u8]) -> Vec<u8> {
    let (iv, ciphertext) = resource.split_at(16);
    cbc::Decryptor::<aes::Aes256>::new_from_slices(key.expose_secret(), iv)
        .unwrap()
        .decrypt_padded_vec::<Pkcs7>(ciphertext)
        .unwrap()
}

#[test]
fn encryptor_writes_pkcs7() {
    let key = ContentKey::generate().unwrap();
    for len in [0usize, 15, 16, 70000] {
        let plaintext: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let resource = encrypt(&key, &plaintext);
        assert_eq!(
            Some(resource.len() as u64),
            encrypted_resource_len(len as u64)
        );
        assert_eq!(independent_decrypt(&key, &resource), plaintext);
        assert_ne!(resource, encrypt(&key, &plaintext));
    }
}

struct CountingReader<'a> {
    data: &'a [u8],
    served: usize,
}

impl Read for CountingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.data.read(buf)?;
        self.served += n;
        Ok(n)
    }
}

struct TricklingReader<'a> {
    data: &'a [u8],
    sizes: std::iter::Cycle<std::slice::Iter<'a, usize>>,
    interrupt: bool,
}

impl<'a> TricklingReader<'a> {
    fn new(data: &'a [u8], sizes: &'a [usize]) -> Self {
        Self {
            data,
            sizes: sizes.iter().cycle(),
            interrupt: true,
        }
    }
}

impl Read for TricklingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let interrupt = self.interrupt;
        self.interrupt = !interrupt;
        if interrupt {
            return Err(ErrorKind::Interrupted.into());
        }
        let size = self.sizes.next().copied().unwrap().min(buf.len());
        self.data.read(&mut buf[..size])
    }
}

fn read_trickled(key: &ContentKey, resource: &[u8], sizes: &[usize]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    ResourceDecryptor::new(key, TricklingReader::new(resource, sizes)).read_to_end(&mut out)?;
    Ok(out)
}

#[derive(Clone, Default)]
struct SharedVec(Rc<RefCell<Vec<u8>>>);

impl Write for SharedVec {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn memory_is_bounded() {
    const MIB: usize = 1 << 20;
    let key = ContentKey::generate().unwrap();
    let plaintext: Vec<u8> = (0..MIB).map(|i| (i % 253) as u8).collect();

    let output = SharedVec::default();
    let mut encryptor = ResourceEncryptor::new(&key, output.clone()).unwrap();
    for chunk in plaintext.chunks(1000) {
        encryptor.write_all(chunk).unwrap();
    }
    let written = output.0.borrow().len();
    assert!(written >= MIB - 4096, "only {written} bytes written");
    encryptor.finish().unwrap();
    let resource = output.0.take();
    assert_eq!(resource.len(), 16 + MIB + 16);

    let mut reader = CountingReader {
        data: &resource,
        served: 0,
    };
    let mut first = vec![0u8; 4096];
    ResourceDecryptor::new(&key, &mut reader)
        .read_exact(&mut first)
        .unwrap();
    assert_eq!(first, plaintext[..4096]);
    assert!(reader.served <= 12 * 1024, "{} bytes served", reader.served);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn decrypts_through_short_and_interrupted_reads(
        plaintext in proptest::collection::vec(any::<u8>(), 0..=10_000),
        sizes in proptest::collection::vec(1usize..=17, 1..64),
    ) {
        let key = ContentKey::generate().unwrap();
        let resource = encrypt(&key, &plaintext);
        prop_assert_eq!(read_trickled(&key, &resource, &sizes).unwrap(), plaintext);

        for resource in malformed_resources() {
            let error = read_trickled(&openssl_key(), &resource, &sizes).unwrap_err();
            prop_assert!(matches!(
                crypto_error(&error),
                CryptoError::MalformedCiphertext
            ));
        }
    }

    #[test]
    fn stream_properties(
        plaintext in proptest::collection::vec(any::<u8>(), 0..=8192),
        chunks in proptest::collection::vec(1usize..=600, 1..64),
        garbage in proptest::collection::vec(any::<u8>(), 0..=512),
    ) {
        let key = ContentKey::generate().unwrap();
        let mut encryptor = ResourceEncryptor::new(&key, Vec::new()).unwrap();
        let mut rest = plaintext.as_slice();
        for size in chunks.iter().cycle() {
            if rest.is_empty() {
                break;
            }
            let (head, tail) = rest.split_at((*size).min(rest.len()));
            encryptor.write_all(head).unwrap();
            rest = tail;
        }
        let resource = encryptor.finish().unwrap();
        prop_assert_eq!(independent_decrypt(&key, &resource), plaintext.clone());

        let mut decrypted = Vec::new();
        ResourceDecryptor::new(&key, resource.as_slice()).read_to_end(&mut decrypted).unwrap();
        prop_assert_eq!(decrypted, plaintext);

        let mut out = Vec::new();
        let _ = ResourceDecryptor::new(&key, garbage.as_slice()).read_to_end(&mut out);
    }
}
