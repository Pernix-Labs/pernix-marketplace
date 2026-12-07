//! Pins the daemon render of the web e2e markdown fixture (p110 R3.7): `web/e2e/markdown.spec.ts`
//! serves `markdown-all.html` as daemon output, so it must stay byte-equal to `render`.

use pernix_api::markdown::{Mode, render};
use pernix_model::ItemId;

const MD: &str = include_str!("../../../web/e2e/fixtures/markdown-all.md");
const HTML: &str = include_str!("../../../web/e2e/fixtures/markdown-all.html");

#[test]
fn fixture_html_is_the_daemon_render() {
    let mode = Mode {
        lines: true,
        // `MD_ALL` in web/e2e/fake/fixtures.ts: the image names this item's attachment.
        item: ItemId::parse("it_0d0ca11001").unwrap(),
    };
    assert_eq!(&*render(MD, mode), HTML);
}
