# Titan V1 CPI Example

> **⚠️ Work in Progress**: This example is under active development and may contain incomplete features or be broken.

A demonstration of Cross-Program Invocation (CPI) integration with the Titan V1 swap protocol on Solana. This example shows how to build a program that interfaces with Titan's smart contracts to perform token swaps.

## Overview

This project demonstrates:
- **CPI Integration**: Template program that performs Cross-Program Invocation calls to the Titan contract
- **Quote Fetching**: Integration with Titan's REST API to fetch swap quotes
- **Local Testing**: Complete simulation environment for testing swaps locally


## Quick Start
Build the contract:
`anchor build`

Run the example test (currently broken working on fixing):
`TITAN_API_KEY="<YOUR KEY HERE>" RPC_URL="<YOUR RPC URL>" cargo test --package titan-v1-cpi-example --lib -- tests::test_swap_cpi --exact --nocapture`