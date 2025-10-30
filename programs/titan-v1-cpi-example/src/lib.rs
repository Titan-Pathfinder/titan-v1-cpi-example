use anchor_lang::prelude::*;
use anchor_lang::solana_program::instruction::{AccountMeta, Instruction};
use anchor_lang::solana_program::program::invoke_signed;

declare_id!("6zGUWJEcBhUME9TBxFnoUiMnSrYtWEz9YzVzMVCHXG7a");
pub const AUTHORITY_SEED: &[u8] = b"authority";

mod titan {
    use anchor_lang::declare_id;
    declare_id!("T1TANpTeScyeqVzzgNViGDNrkQ6qHz9KrSBS4aNXvGT");
}

#[derive(Clone)]
pub struct Titan;

impl anchor_lang::Id for Titan {
    fn id() -> Pubkey {
        titan::id()
    }
}

#[program]
pub mod titan_v1_cpi_example {

    use super::*;

    pub fn swap_cpi(ctx: Context<SwapCpi>, data: Vec<u8>) -> Result<()> {
        let bump = ctx.bumps.program_authority.to_le_bytes();
        let signers_seeds = &[&[AUTHORITY_SEED, &bump][..]];

        let accounts = ctx
            .remaining_accounts
            .iter()
            .map(|acc| AccountMeta {
                pubkey: *acc.key,
                is_signer: acc.is_signer,
                is_writable: acc.is_writable,
            })
            .collect::<Vec<_>>();

        let titan_swap_ixn = Instruction {
            program_id: titan::id(),
            accounts,
            data,
        };

        invoke_signed(&titan_swap_ixn, ctx.remaining_accounts, signers_seeds)?;

        Ok(())
    }
}

#[derive(Accounts)]
#[instruction(data: Vec<u8>)]
pub struct SwapCpi<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(mut, seeds = [AUTHORITY_SEED], bump)]
    pub program_authority: SystemAccount<'info>,
    pub titan_program: Program<'info, Titan>,
}

#[cfg(test)]
mod tests {
    use anchor_lang::solana_program::message::v0::Message;
    use anchor_lang::solana_program::message::VersionedMessage;
    use anchor_lang::Id;
    use litesvm::LiteSVM;
    use reqwest::blocking::Client;
    use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
    use rstest::{fixture, rstest};
    use solana_account::Account;
    use solana_account::WritableAccount;
    use solana_address_lookup_table_interface::state::AddressLookupTable;
    use solana_instruction::Instruction;
    use solana_keypair::Keypair;
    use solana_program::address_lookup_table::AddressLookupTableAccount;
    use solana_program_pack::Pack;
    use solana_pubkey::Pubkey;
    use solana_rpc_client::rpc_client::RpcClient;
    use solana_signer::Signer;
    use solana_transaction::versioned::VersionedTransaction;
    use solana_transaction::Transaction;
    use spl_associated_token_account::get_associated_token_address;
    use spl_token::state::{Account as TokenAccountInterface, AccountState};
    use std::collections::HashSet;

    use titan_api_codec::dec::messagepack::MessagePackDecoder;
    use titan_api_codec::dec::Decoder;
    use titan_api_types::ws::v1::SwapQuotes;

    use crate::Titan;

    pub const USDC: Pubkey = Pubkey::from_str_const("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
    pub const USDT: Pubkey = Pubkey::from_str_const("Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB");

    fn get_swap_quotes(
        input_mint: Pubkey,
        output_mint: Pubkey,
        amount: u64,
        auth_bearer: String,
        user: Pubkey,
        output_account: Option<Pubkey>,
        slippage_bps: u16,
    ) -> eyre::Result<SwapQuotes> {
        let client = Client::new();
        let url = "https://partners.api.titan.exchange/api/v1/quote/swap";

        let mut query = vec![
            ("inputMint", input_mint.to_string()),
            ("outputMint", output_mint.to_string()),
            ("amount", amount.to_string()),
            ("userPublicKey", user.to_string()),
            ("createOutputTokenAccount", "true".to_string()),
            ("slippageBps", slippage_bps.to_string()),
            ("numQuotes", "1".to_string()),
            ("providers", "Titan".to_string()),
        ];

        if let Some(output_account) = output_account {
            query.push(("outputAccount", output_account.to_string()));
        }

        let response = client
            .get(url)
            .query(&query)
            .header(AUTHORIZATION, format!("Bearer {}", auth_bearer))
            .header(CONTENT_TYPE, "application/json")
            .send()?;

        let raw = response.bytes()?;
        let decoder = MessagePackDecoder::default();
        let value: SwapQuotes = decoder.decode(raw)?;
        Ok(value)
    }

    pub fn generate_associated_token_account(
        owner: &Pubkey,
        mint: &Pubkey,
        amount: u64,
        token_program: &Pubkey,
    ) -> (Pubkey, Account) {
        let wallet_address = *owner;
        let mint = *mint;
        let token_program_id = *token_program;
        let token_account_address =
            spl_associated_token_account::get_associated_token_address_with_program_id(
                &wallet_address,
                &mint,
                &token_program_id,
            );
        let mut account = Account::new(1_000_000_000, 165, &token_program_id);
        let account_data = TokenAccountInterface {
            mint,
            owner: wallet_address,
            state: AccountState::Initialized,
            amount,
            ..TokenAccountInterface::default()
        };

        account_data.pack_into_slice(account.data_as_mut_slice());

        (
            Pubkey::new_from_array(token_account_address.to_bytes()),
            account,
        )
    }

    pub struct Context {
        pub litesvm: LiteSVM,
        pub signer: Keypair,
        pub rpc: RpcClient,
        pub pda_signer: Pubkey,
    }

    #[fixture]
    fn context() -> Context {
        let mut litesvm = LiteSVM::new()
            .with_blockhash_check(false)
            .with_sigverify(false);

        let program_id = crate::ID;

        litesvm.add_program(
            program_id,
            include_bytes!("../../../target/deploy/titan_v1_cpi_example.so"),
        );

        // TODO: Need to load in more programs that Titan depends on.

        let signer = Keypair::new();
        // Airdrop 1000 SOL to the test keypair
        litesvm
            .airdrop(&signer.pubkey(), 1000000000000)
            .expect("Airdrop failed");

        let rpc = RpcClient::new(std::env::var("RPC_URL").expect("RPC_URL not set"));

        let pda_signer = Pubkey::find_program_address(&[crate::AUTHORITY_SEED], &program_id).0;

        litesvm
            .airdrop(&pda_signer, 1000000000)
            .expect("Airdrop failed");

        Context {
            litesvm,
            signer,
            rpc,
            pda_signer,
        }
    }

    #[rstest]
    fn test_swap_cpi(context: Context) -> eyre::Result<()> {
        let Context {
            mut litesvm,
            signer,
            rpc,
            pda_signer,
        } = context;

        let signer_pubkey = signer.pubkey();

        let (input_pda_ata, input_pda_account) =
            generate_associated_token_account(&signer_pubkey, &USDC, 1000000000, &spl_token::ID);
        let (output_pda_ata, output_pda_account) =
            generate_associated_token_account(&pda_signer, &USDT, 1000000000, &spl_token::ID);

        litesvm.set_account(input_pda_ata, input_pda_account)?;
        litesvm.set_account(output_pda_ata, output_pda_account)?;

        // TODO: Create these ATAs in LiteSVM
        let swap_quote = get_swap_quotes(
            USDC,
            USDT,
            1_000_000,
            std::env::var("TITAN_API_KEY").expect("TITAN_API_KEY not set"),
            signer_pubkey,
            None,
            5,
        )?;

        let titan_quote = swap_quote
            .quotes
            .get("Titan")
            .expect("No Titan quote found, you may need to keep retrying...");

        let mut accounts_to_fetch = HashSet::<Pubkey>::new();

        titan_quote.instructions.iter().for_each(|ix| {
            ix.accounts.iter().for_each(|acc| {
                let pubkey = Pubkey::new_from_array(acc.pubkey.to_bytes());
                accounts_to_fetch.insert(pubkey);
            })
        });
        titan_quote.address_lookup_tables.iter().for_each(|alt| {
            let pubkey = Pubkey::new_from_array(alt.to_bytes());
            accounts_to_fetch.insert(pubkey);
        });

        // 1. Gather all accounts from RPC
        let accounts_to_fetch_vec: Vec<Pubkey> = accounts_to_fetch.into_iter().collect();
        let accounts = rpc.get_multiple_accounts(&accounts_to_fetch_vec).unwrap();
        // 2. Load them into LiteSVM
        accounts_to_fetch_vec
            .iter()
            .zip(accounts)
            .for_each(|(pubkey, account)| {
                if let Some(account) = account {
                    if !account.executable {
                        let _ = litesvm.set_account(*pubkey, account);
                    }
                }
            });
        // 3. Special handling for PDA call, technically its the PDA who's signing the CPI
        let mut instructions: Vec<Instruction> = titan_quote
            .instructions
            .clone()
            .into_iter()
            .map(|ix| ix.into())
            .collect::<Vec<_>>();

        let input_ata_to_replace =
            spl_associated_token_account::get_associated_token_address(&signer_pubkey, &USDC);
        let output_ata_to_replace =
            spl_associated_token_account::get_associated_token_address(&signer_pubkey, &USDT);

        instructions.iter_mut().for_each(|ix| {
            ix.accounts.iter_mut().for_each(|acc| {
                let pubkey = Pubkey::new_from_array(acc.pubkey.to_bytes());
                if pubkey == signer_pubkey {
                    acc.pubkey = pda_signer;
                } else if pubkey == input_ata_to_replace {
                    acc.pubkey = input_pda_ata.into();
                } else if pubkey == output_ata_to_replace {
                    acc.pubkey = output_pda_ata.into();
                }
            });
        });

        // Pick out the titan transaction
        let titan_ixn = instructions
            .iter()
            .find(|ix| ix.program_id == Titan::id())
            .expect("No Titan CPI instruction found");

        let mut data = vec![9, 201, 112, 216, 120, 132, 54, 13];
        data.extend_from_slice(&titan_ixn.data);

        let cpi_ixn = Instruction {
            program_id: crate::ID,
            accounts: titan_ixn.accounts.clone(),
            data,
        };

        let address_lookup_table_accounts = titan_quote
            .address_lookup_tables
            .iter()
            .filter_map(|alt| {
                let address: Pubkey = (*alt).into();
                if let Some(account) = litesvm.get_account(&address) {
                    if let Ok(alt_state) = AddressLookupTable::deserialize(&account.data) {
                        return Some(AddressLookupTableAccount {
                            key: address,
                            addresses: alt_state.addresses.to_vec(),
                        });
                    }
                }
                None
            })
            .collect::<Vec<AddressLookupTableAccount>>();

        // Attempt to simulate the transaction
        let blockhash = litesvm.latest_blockhash();
        let message = Message::try_compile(
            &signer_pubkey,
            &[cpi_ixn],
            &address_lookup_table_accounts,
            blockhash,
        )?;

        let txn = VersionedTransaction {
            message: VersionedMessage::V0(message),
            signatures: vec![solana_signature::Signature::default(); 1],
        };

        match litesvm.simulate_transaction(txn) {
            Ok(sim_result) => {
                println!("Simulation logs:");
                sim_result.meta.logs.iter().for_each(|log| {
                    println!("{}", log);
                });
            }
            Err(e) => {
                println!("Simulation error: {:?}", e);
                panic!("Simulation failed");
            }
        }

        Ok(())
    }
}
