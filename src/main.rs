fn main() {
    println!("Hello, world!");
}

#[cfg(test)]
mod test {
    #[test]
    /// Validating CI
    #[allow(clippy::assertions_on_constants)]
    fn passes() {
        assert!(true);
    }
}
