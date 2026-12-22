//! Attachment serving headers per media type (api-gaps R9): `Content-Type`,
//! `Content-Disposition`, nosniff and CSP, so a header change cannot make an upload executable.

mod support;

use serde_json::json;
use support::Daemon;
use support::world::*;

const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";

#[tokio::test(flavor = "current_thread")]
async fn every_media_type_serves_pinned_headers() {
    let mut d = Daemon::new("att-headers");
    one_repo(&d, "alice", &[]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let id = create(&h, "c1", "task", "Headers").await;

    // `image/svg+xml` is refused at upload, so SVG bytes arrive under a non-image type.
    let refused = upload_reply(&h, &id, "image/svg+xml", SVG).await;
    assert_eq!(err(&refused, 422)["kind"], "rule");

    // (name, declared type, bytes, served Content-Type, Content-Disposition)
    let cases: [(&str, &str, &[u8], &str, &str); 8] = [
        (
            "a.png",
            "image/png",
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
            "image/png",
            "inline",
        ),
        (
            "a.jpg",
            "image/jpeg",
            b"\xff\xd8\xff\xe0\0\x10JFIF",
            "image/jpeg",
            "inline",
        ),
        (
            "a.gif",
            "image/gif",
            b"GIF89a\x01\0\x01\0",
            "image/gif",
            "inline",
        ),
        (
            "a.webp",
            "image/webp",
            b"RIFF\x24\0\0\0WEBPVP8 ",
            "image/webp",
            "inline",
        ),
        (
            "a.md",
            "text/markdown",
            b"# t\n",
            "text/plain; charset=utf-8",
            "inline",
        ),
        ("a.svg", "text/xml", SVG, "text/xml", "attachment"),
        (
            "a.html",
            "text/html",
            b"<script>alert(1)</script>",
            "text/html",
            "attachment",
        ),
        (
            "a.bin",
            "application/octet-stream",
            b"\0\x01",
            "application/octet-stream",
            "attachment",
        ),
    ];
    for (i, (name, ct, body, ..)) in cases.iter().enumerate() {
        let mut add = attachment(name, &upload(&h, &id, ct, body).await);
        add["kind"] = json!("add-attachment");
        ok(&cmd(&h, &id, &format!("f{i}"), &add).await);
    }
    let view = item(&h, &id).await;
    for (name, _, body, ct, disp) in cases {
        let at = attachment_id(&view, name);
        let r = h.get(&format!("/api/items/{id}/attachments/{at}")).await;
        assert_eq!(r.status, 200, "{name}");
        assert_eq!(r.headers["content-type"], ct, "{name}");
        assert_eq!(r.headers["content-disposition"], disp, "{name}");
        assert_eq!(r.headers["x-content-type-options"], "nosniff", "{name}");
        assert_eq!(
            r.headers["content-security-policy"], "default-src 'self'; img-src 'self' blob:",
            "{name}"
        );
        assert_eq!(r.body, body, "{name}");
    }
    d.stop();
}

async fn upload_reply(c: &support::Client, id: &str, ct: &str, body: &[u8]) -> support::Reply {
    c.clone()
        .header("content-type", ct)
        .send(
            "POST",
            &format!("/api/items/{id}/uploads"),
            bytes::Bytes::copy_from_slice(body),
        )
        .await
}
