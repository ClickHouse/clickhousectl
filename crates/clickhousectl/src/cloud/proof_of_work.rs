//! Solver for the proof of work `POST /v1/claimable` may ask for.
//!
//! The algorithm is `vdf-wesolowski-rsa2048-v1`: a Wesolowski verifiable
//! delay function over the RSA group of the RSA-2048 challenge number `N`.
//! The `POST /v1/claimable/challenge` description has the full steps:
//!
//! 1. `x` comes from the challenge seed (`derive_input`).
//! 2. `y = x^(2^t) mod N`: `t` squarings in a row.
//! 3. `ℓ = hash_to_prime(x, y, t)`.
//! 4. `π = x^⌊2^t / ℓ⌋ mod N`.
//!
//! `-1` has order 2 mod `N`, so every value is sent as the smaller of `v`
//! and `N - v` (`normalize`).

use crypto_bigint::modular::{FixedMontyForm, FixedMontyParams};
use crypto_bigint::{Odd, U128, U2048};
use sha2::{Digest, Sha256};

pub const ALGORITHM: &str = "vdf-wesolowski-rsa2048-v1";

/// The RSA-2048 challenge number. Nobody knows its factors, so the group
/// order is unknown.
const MODULUS: U2048 = U2048::from_be_hex(concat!(
    "c7970ceedcc3b0754490201a7aa613cd73911081c790f5f1a8726f463550bb5b",
    "7ff0db8e1ea1189ec72f93d1650011bd721aeeacc2acde32a04107f0648c2813",
    "a31f5b0b7765ff8b44b4b6ffc93384b646eb09c7cf5e8592d40ea33c80039f35",
    "b4f14a04b51f7bfd781be4d1673164ba8eb991c2c4d730bbbe35f592bdef524a",
    "f7e8daefd26c66fc02c479af89d64d373f442709439de66ceb955f3ea37d5159",
    "f6135809f85334b5cb1813addc80cd05609f10ac6a95ad65872c909525bdad32",
    "bc729592642920f24c61dc5b3c3b7923e56b16a4d9d373d8721f24a3fc0f1b31",
    "31f55615172866bccc30f95054c824e733a5eb6817f7bc16399d48c6361cc7e5",
));

const INPUT_DOMAIN: &[u8] = b"clickhouse-claimable-vdf-v1/x";
const PRIME_DOMAIN: &[u8] = b"clickhouse-claimable-vdf-v1/prime";
const SEED_BYTES: usize = 32;

/// How many steps run between two progress reports.
const PROGRESS_INTERVAL: u64 = 1 << 14;

/// A solved challenge, encoded for `ClaimableProofOfWork`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Solution {
    pub y: String,
    pub pi: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SolveError {
    #[error("the challenge seed is not 64 lowercase hex characters")]
    InvalidSeed,
    #[error("the challenge difficulty is not between 1 and {MAX_DIFFICULTY}")]
    InvalidDifficulty,
}

/// The server's highest difficulty. A larger `t` would keep the CLI busy for
/// hours, long after the challenge expires.
pub const MAX_DIFFICULTY: u64 = 1_000_000_000;

/// Solves a challenge. Runs `2 * t` modular squarings, so it takes seconds:
/// call it off the async runtime. `progress` gets the number of steps done,
/// out of `2 * t`.
pub fn solve(seed: &str, t: i64, mut progress: impl FnMut(u64)) -> Result<Solution, SolveError> {
    let t = u64::try_from(t)
        .ok()
        .filter(|t| (1..=MAX_DIFFICULTY).contains(t))
        .ok_or(SolveError::InvalidDifficulty)?;
    let x = derive_input(&decode_seed(seed)?);
    let params = FixedMontyParams::new_vartime(Odd::new(MODULUS).expect("N is odd"));
    let x_monty = FixedMontyForm::new(&x, &params);

    let mut y = x_monty;
    for step in 1..=t {
        y = y.square();
        if step.is_multiple_of(PROGRESS_INTERVAL) {
            progress(step);
        }
    }
    let y = normalize(y.retrieve());
    let prime = hash_to_prime(&x, &y, t);

    // Long division of 2^t by ℓ, one bit at a time: π collects x^⌊2^t / ℓ⌋.
    let mut pi = FixedMontyForm::one(&params);
    let mut remainder: u128 = 1;
    for step in 1..=t {
        // 2 * remainder < 2ℓ can overflow u128; one subtraction brings it below ℓ.
        let overflow = remainder >> 127 == 1;
        remainder <<= 1;
        pi = pi.square();
        if overflow || remainder >= prime {
            remainder = remainder.wrapping_sub(prime);
            pi = pi.mul(&x_monty);
        }
        if step.is_multiple_of(PROGRESS_INTERVAL) {
            progress(t + step);
        }
    }
    progress(2 * t);

    Ok(Solution {
        y: encode(&y),
        pi: encode(&normalize(pi.retrieve())),
    })
}

fn decode_seed(seed: &str) -> Result<[u8; SEED_BYTES], SolveError> {
    let is_lower_hex = |b: &u8| b.is_ascii_digit() || (b'a'..=b'f').contains(b);
    if seed.len() != SEED_BYTES * 2 || !seed.as_bytes().iter().all(is_lower_hex) {
        return Err(SolveError::InvalidSeed);
    }
    let mut bytes = [0u8; SEED_BYTES];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte =
            u8::from_str_radix(&seed[i * 2..i * 2 + 2], 16).map_err(|_| SolveError::InvalidSeed)?;
    }
    Ok(bytes)
}

/// The smaller of `v` and `N - v`.
fn normalize(value: U2048) -> U2048 {
    let negated = MODULUS.wrapping_sub(&value);
    if negated < value { negated } else { value }
}

/// 256 bytes, big-endian, as 512 lowercase hex characters.
fn encode(value: &U2048) -> String {
    value
        .to_be_bytes()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `x`: eight SHA-256 blocks of the seed, read as a big-endian number, mod
/// `N`, normalized.
fn derive_input(seed: &[u8; SEED_BYTES]) -> U2048 {
    let mut bytes = [0u8; 256];
    for (counter, block) in bytes.as_chunks_mut::<32>().0.iter_mut().enumerate() {
        let digest = Sha256::new()
            .chain_update(INPUT_DOMAIN)
            .chain_update([counter as u8])
            .chain_update(seed)
            .finalize();
        block.copy_from_slice(&digest);
    }
    let value = U2048::from_be_slice(&bytes);
    // The value is below 2^2048 < 2N, so one subtraction reduces it.
    normalize(if value >= MODULUS {
        value.wrapping_sub(&MODULUS)
    } else {
        value
    })
}

/// `ℓ`: the first 16 bytes of SHA-256(domain, x, y, t), with the top and
/// bottom bits set, then the next odd number `is_prime` accepts.
fn hash_to_prime(x: &U2048, y: &U2048, t: u64) -> u128 {
    let digest = Sha256::new()
        .chain_update(PRIME_DOMAIN)
        .chain_update(x.to_be_bytes().as_ref())
        .chain_update(y.to_be_bytes().as_ref())
        .chain_update(t.to_be_bytes())
        .finalize();
    let head: [u8; 16] = digest[..16].try_into().expect("SHA-256 has 32 bytes");
    let mut candidate = u128::from_be_bytes(head) | (1 << 127) | 1;
    while !is_prime(candidate) {
        // A prime gap at the top of u128 is too unlikely to handle.
        candidate = candidate
            .checked_add(2)
            .expect("a prime below 2^128 follows the candidate");
    }
    candidate
}

const SMALL_PRIMES: [u16; 168] = small_primes();

const fn small_primes() -> [u16; 168] {
    let mut primes = [0u16; 168];
    let mut count = 0;
    let mut n = 2;
    while n < 1000 {
        let mut d = 2;
        let mut is_prime = true;
        while d * d <= n {
            if n % d == 0 {
                is_prime = false;
                break;
            }
            d += 1;
        }
        if is_prime {
            primes[count] = n;
            count += 1;
        }
        n += 1;
    }
    primes
}

/// Trial division by the primes below 1000, then Miller–Rabin with the first
/// 20 primes as bases, exactly as the server checks it.
fn is_prime(candidate: u128) -> bool {
    for &prime in &SMALL_PRIMES {
        let prime = u128::from(prime);
        if candidate == prime {
            return true;
        }
        if candidate.is_multiple_of(prime) {
            return false;
        }
    }
    // Every candidate left is odd and above 1000.
    let modulus = Odd::new(U128::from_u128(candidate)).expect("candidate is odd");
    let params = FixedMontyParams::new_vartime(modulus);
    let one = FixedMontyForm::one(&params);
    let minus_one = -one;
    let s = (candidate - 1).trailing_zeros();
    let d = U128::from_u128((candidate - 1) >> s);
    'bases: for &base in &SMALL_PRIMES[..20] {
        let mut x =
            FixedMontyForm::new(&U128::from_u128(u128::from(base)), &params).pow_vartime(&d);
        if x == one || x == minus_one {
            continue;
        }
        for _ in 1..s {
            x = x.square();
            if x == minus_one {
                continue 'bases;
            }
        }
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Vectors {
        algorithm: String,
        vectors: Vec<Vector>,
    }

    #[derive(Deserialize)]
    struct Vector {
        seed: String,
        t: i64,
        x: String,
        prime: String,
        y: String,
        pi: String,
    }

    /// Shared with the server, which checks the same values.
    fn vectors() -> Vectors {
        serde_json::from_str(include_str!(
            "testdata/claimable-proof-of-work-vectors.json"
        ))
        .unwrap()
    }

    fn parse(hex: &str) -> U2048 {
        U2048::from_be_hex(hex)
    }

    #[test]
    fn vectors_use_this_algorithm() {
        assert_eq!(vectors().algorithm, ALGORITHM);
    }

    #[test]
    fn derives_the_input_of_each_vector() {
        for v in vectors().vectors {
            assert_eq!(
                encode(&derive_input(&decode_seed(&v.seed).unwrap())),
                v.x,
                "seed {}",
                v.seed
            );
        }
    }

    #[test]
    fn derives_the_prime_of_each_vector() {
        for v in vectors().vectors {
            let prime = hash_to_prime(&parse(&v.x), &parse(&v.y), v.t as u64);
            assert_eq!(
                format!("{prime:032x}"),
                v.prime,
                "seed {} t {}",
                v.seed,
                v.t
            );
        }
    }

    #[test]
    fn solves_each_vector() {
        for v in vectors().vectors {
            let solution = solve(&v.seed, v.t, |_| {}).unwrap();
            assert_eq!(
                solution,
                Solution { y: v.y, pi: v.pi },
                "seed {} t {}",
                v.seed,
                v.t
            );
        }
    }

    #[test]
    fn reports_progress_up_to_twice_the_difficulty() {
        let mut reports = Vec::new();
        solve(&"ab".repeat(32), 40_000, |done| reports.push(done)).unwrap();
        assert!(reports.windows(2).all(|w| w[0] <= w[1]), "{reports:?}");
        assert_eq!(reports.last(), Some(&80_000));
    }

    #[test]
    fn rejects_a_bad_seed() {
        for seed in [
            "",
            &"AB".repeat(32),
            &"ab".repeat(31),
            &"ab".repeat(33),
            &"zz".repeat(32),
        ] {
            assert_eq!(
                solve(seed, 1, |_| {}),
                Err(SolveError::InvalidSeed),
                "{seed:?}"
            );
        }
    }

    #[test]
    fn rejects_a_bad_difficulty() {
        for t in [0, -1, 1_000_000_001] {
            assert_eq!(
                solve(&"ab".repeat(32), t, |_| {}),
                Err(SolveError::InvalidDifficulty)
            );
        }
    }

    #[test]
    fn is_prime_matches_known_numbers() {
        // 2^127 - 1 is a Mersenne prime; 2^127 + 29 is the first prime above 2^127.
        assert!(is_prime((1 << 127) - 1));
        assert!(is_prime((1 << 127) + 29));
        assert!(!is_prime((1 << 127) + 27));
        assert!(is_prime(997));
        assert!(!is_prime(7 * 1_000_003));
        // A strong pseudoprime to the first 9 prime bases, with no factor below 1000.
        assert!(!is_prime(3_825_123_056_546_413_051));
    }
}
