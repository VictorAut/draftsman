fn version_line() -> String {
    format!("draftsman {}", env!("CARGO_PKG_VERSION"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.as_slice() == ["--version"] {
        println!("{}", version_line());
    } else {
        println!("draftsman");
    }
}

#[cfg(test)]
mod tests {
    use super::version_line;

    #[test]
    fn version_line_matches_crate_package_version() {
        assert_eq!(
            version_line(),
            format!("draftsman {}", env!("CARGO_PKG_VERSION"))
        );
    }
}
