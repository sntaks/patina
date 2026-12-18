//! Every HTTP client is built here, so they all trust the same roots.

/// Android has no system verifier without JNI setup, so it trusts Mozilla's
/// root store compiled into the app; desktop uses the platform verifier.
pub(crate) fn client_builder() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder();
    #[cfg(target_os = "android")]
    let builder = builder.tls_certs_only(
        webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .filter_map(|der| reqwest::Certificate::from_der(der).ok()),
    );
    builder
}
