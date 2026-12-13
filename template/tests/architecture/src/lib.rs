//! Rules the compiler and clippy cannot express. Every failure message says how to fix it.
//! See ARCHITECTURE.md and docs/references/api-standards.md. Run: `just arch`.

#[cfg(test)]
mod api_standards;
#[cfg(test)]
mod conventions;
#[cfg(test)]
mod layers;
#[cfg(test)]
mod source;
#[cfg(test)]
mod test_architecture;
#[cfg(test)]
mod test_coverage;
