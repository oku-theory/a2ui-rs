use rstest::rstest;
use speculoos::prelude::*;

use super::{Source, UrlPolicy, scheme};

#[rstest]
#[case::http("http://example.com/a.png")]
#[case::https("https://example.com/a.png")]
#[case::upper_case("HTTPS://example.com/a.png")]
#[case::path_relative("images/a.png")]
#[case::root_relative("/images/a.png")]
#[case::scheme_relative("//cdn.example.com/a.png")]
#[case::query_only("?v=2")]
#[case::colon_after_a_slash("a/b:c")]
#[case::empty("")]
fn check_admits_http_https_and_relative_references(#[case] url: &str) {
    assert_that!(UrlPolicy::default().check(url)).is_true();
}

#[rstest]
#[case::javascript("javascript:alert(1)")]
#[case::vbscript("vbscript:msgbox(1)")]
#[case::data_html("data:text/html,<script>alert(1)</script>")]
#[case::data_image("data:image/png;base64,AAAA")]
#[case::file("file:///etc/passwd")]
#[case::blob("blob:https://example.com/1")]
#[case::ftp("ftp://example.com/a.png")]
#[case::mixed_case("JaVaScRiPt:alert(1)")]
#[case::leading_space("  javascript:alert(1)")]
#[case::leading_control("\u{1}\u{1f}javascript:alert(1)")]
#[case::tab_inside("java\tscript:alert(1)")]
#[case::newline_inside("java\nscript:alert(1)")]
#[case::carriage_return_inside("jav\rascript:alert(1)")]
#[case::http_lookalike("https+evil:x")]
#[case::bare_colon_scheme("x:")]
fn check_refuses_every_other_scheme_however_spelled(#[case] url: &str) {
    assert_that!(UrlPolicy::default().check(url)).is_false();
}

#[rstest]
#[case::lowered("HtTpS://x", Some("https"))]
#[case::trimmed(" \u{0}http://x \u{7}", Some("http"))]
#[case::tabs_and_newlines_dropped("h\tt\nt\rp://x", Some("http"))]
#[case::scheme_characters("a+b-c.d:x", Some("a+b-c.d"))]
#[case::leading_digit("1http://x", None)]
#[case::leading_plus("+http://x", None)]
#[case::slash_before_colon("http/x:y", None)]
#[case::no_colon("http", None)]
#[case::non_ascii_letter("ｊavascript:x", None)]
fn scheme_reads_the_url_as_the_parser_does(#[case] url: &str, #[case] expected: Option<&str>) {
    assert_that!(scheme(url)).is_equal_to(expected.map(str::to_owned));
}

#[test]
fn narrowed_refuses_what_the_host_refuses_and_admits_the_rest() {
    let policy = UrlPolicy::narrowed(|url| url.starts_with("https://cdn.example.com/"));

    assert_that!(policy.check("https://cdn.example.com/a.png")).is_true();
    assert_that!(policy.check("https://tracker.example.net/p.gif")).is_false();
}

#[test]
fn narrowed_cannot_widen_past_the_closed_set() {
    let policy = UrlPolicy::narrowed(|_| true);

    assert_that!(policy.check("javascript:alert(1)")).is_false();
    assert_that!(policy.check("data:image/png;base64,AAAA")).is_false();
}

#[test]
fn narrowed_is_never_asked_about_a_refused_scheme() {
    let asked = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = std::rc::Rc::clone(&asked);
    let policy = UrlPolicy::narrowed(move |_| {
        seen.set(true);
        true
    });

    assert_that!(policy.check("javascript:alert(1)")).is_false();
    assert_that!(asked.get()).is_false();
}

#[rstest]
#[case::allowed("https://example.com/a.png", Source::Allowed("https://example.com/a.png".to_owned()))]
#[case::refused("javascript:alert(1)", Source::Blocked)]
#[case::empty("", Source::Empty)]
#[case::blank(" \t\n", Source::Empty)]
fn source_of_a_url_is_its_url_blocked_or_empty(#[case] url: &str, #[case] expected: Source) {
    assert_that!(Source::of(url.to_owned(), &UrlPolicy::default())).is_equal_to(expected);
}

#[test]
fn source_url_is_set_only_when_allowed() {
    assert_that!(Source::Allowed("a.png".to_owned()).url()).is_equal_to(Some("a.png".to_owned()));
    assert_that!(Source::Blocked.url()).is_none();
    assert_that!(Source::Empty.url()).is_none();
}
