#[test]
fn kept() {}
#[test]
#[ignore]
fn ignored() {}
#[test]
fn failing() {
    panic!("no");
}
mod nested {
    #[test]
    fn deep() {}
}
