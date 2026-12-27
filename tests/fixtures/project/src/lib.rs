pub fn one() -> u8 {
    1
}
mod inner {
    #[cfg(test)]
    mod tests {
        #[test]
        fn unit_in_lib() {
            assert_eq!(super::super::one(), 1);
        }
    }
}
