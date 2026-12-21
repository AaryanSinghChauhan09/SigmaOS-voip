# SigmaOS-voip

Parses SIP request and status messages (RFC 3261 subset): start line, Via/From/To/CSeq/Call-ID/Contact/Max-Forwards headers, Content-Length body split, and compact-header forms. Std-only

## Overview

`SigmaOS-voip` — Parses SIP request and status messages (RFC 3261 subset): start line, Via/From/To/CSeq/Call-ID/Contact/Max-Forwards headers, Content-Length body split, and compact-header forms. Std-only. It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
