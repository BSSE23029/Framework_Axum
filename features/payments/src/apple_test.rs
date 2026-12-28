use super::*;
use std::path::PathBuf;
use std::process::Command;

const INTER_EXT: &str =
    "basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign\n1.2.840.113635.100.6.2.1=ASN1:NULL\n";
const LEAF_EXT: &str = "basicConstraints=critical,CA:FALSE\n1.2.840.113635.100.6.11.1=ASN1:NULL\n";

/// Throwaway certificates made with the `openssl` command.
struct Pki(PathBuf);

impl Pki {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fw-apple-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn openssl(&self, args: &str) {
        let out = Command::new("openssl")
            .args(args.split_whitespace())
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args}: {}", String::from_utf8_lossy(&out.stderr));
    }

    fn key(&self, name: &str, curve: &str) {
        self.openssl(&format!(
            "genpkey -algorithm EC -pkeyopt ec_paramgen_curve:{curve} -out {name}.key"
        ));
    }

    /// A self-signed root carrying exactly Apple's root names, with our own key.
    fn fake_root(&self) -> Vec<u8> {
        std::fs::write(self.0.join("apple.cer"), ROOT_G3).unwrap();
        self.key("root", "P-384");
        self.openssl("x509 -inform der -in apple.cer -signkey root.key -days 30 -sha384 -out root.pem");
        self.der("root")
    }

    fn issue(&self, name: &str, curve: &str, issuer: &str, ext: &str) -> Vec<u8> {
        self.key(name, curve);
        std::fs::write(self.0.join(format!("{name}.ext")), ext).unwrap();
        self.openssl(&format!(
            "req -new -key {name}.key -subj /CN={name}/O=Apple_Inc./C=US -out {name}.csr"
        ));
        self.openssl(&format!(
            "x509 -req -in {name}.csr -CA {issuer}.pem -CAkey {issuer}.key -set_serial 7 -days 30 -sha384 \
             -extfile {name}.ext -out {name}.pem"
        ));
        self.der(name)
    }

    fn der(&self, name: &str) -> Vec<u8> {
        self.openssl(&format!("x509 -in {name}.pem -outform der -out {name}.der"));
        std::fs::read(self.0.join(format!("{name}.der"))).unwrap()
    }

    fn jws(&self, signer: &str, chain: &[&[u8]]) -> String {
        let mut header = Header::new(Algorithm::ES256);
        header.x5c = Some(chain.iter().map(|c| STANDARD.encode(c)).collect());
        let pem = std::fs::read(self.0.join(format!("{signer}.key"))).unwrap();
        let claims = serde_json::json!({ "bundleId": "com.test.app" });
        jsonwebtoken::encode(&header, &claims, &EncodingKey::from_ec_pem(&pem).unwrap()).unwrap()
    }
}

impl Drop for Pki {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Anyone can copy Apple's names onto their own certificates and append Apple's real root.
#[test]
fn forged_chain_with_apple_names_is_rejected() {
    let pki = Pki::new("forged");
    pki.fake_root();
    let inter = pki.issue("inter", "P-384", "root", INTER_EXT);
    let leaf = pki.issue("leaf", "P-256", "inter", LEAF_EXT);
    let token = pki.jws("leaf", &[&leaf, &inter, ROOT_G3]);
    let result = verify_jws(&token);
    assert!(result.is_err(), "forged Apple payload was accepted: {result:?}");
}

#[test]
fn chain_checks() {
    let pki = Pki::new("chain");
    let root = pki.fake_root();
    let inter = pki.issue("inter", "P-384", "root", INTER_EXT);
    let leaf = pki.issue("leaf", "P-256", "inter", LEAF_EXT);
    let now = Utc::now().timestamp() + 5;
    let good = pki.jws("leaf", &[&leaf, &inter, &root]);
    assert_eq!(verify_against(&good, &root, now).unwrap()["bundleId"], "com.test.app");
    // Out of date.
    assert!(verify_against(&good, &root, now + 90 * 86_400).is_err());
    // Signed by a key the chain does not hold.
    pki.key("other", "P-256");
    assert!(verify_against(&pki.jws("other", &[&leaf, &inter, &root]), &root, now).is_err());
    // A certificate without Apple's marker must not sign payments.
    let plain = pki.issue("plain", "P-256", "inter", "basicConstraints=critical,CA:FALSE\n");
    assert!(verify_against(&pki.jws("plain", &[&plain, &inter, &root]), &root, now).is_err());
}

#[test]
fn signature_check_accepts_apples_own_root() {
    let (_, root) = X509Certificate::from_der(ROOT_G3).unwrap();
    assert!(signed_by(&root, &root));
}
