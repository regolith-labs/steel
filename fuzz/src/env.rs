use std::collections::HashSet;
use std::path::Path;

use litesvm::types::TransactionResult;
use litesvm::LiteSVM;
use solana_program::program_pack::Pack;
use solana_sdk::{
    account::Account, clock::Clock, instruction::Instruction, message::Message,
    native_token::LAMPORTS_PER_SOL, pubkey::Pubkey, signature::Keypair, signer::Signer,
    system_program, transaction::Transaction,
};
use spl_associated_token_account::get_associated_token_address;

pub type TxOutcome = TransactionResult;

pub trait TxOutcomeExt {
    fn succeeded(&self) -> bool;
    fn failed(&self) -> bool;
}

impl TxOutcomeExt for TxOutcome {
    fn succeeded(&self) -> bool {
        self.is_ok()
    }

    fn failed(&self) -> bool {
        self.is_err()
    }
}

pub struct FuzzEnv {
    svm: LiteSVM,
    payer: Keypair,
}

impl Default for FuzzEnv {
    fn default() -> Self {
        Self::new()
    }
}

impl FuzzEnv {
    pub fn new() -> Self {
        Self::with_payer_lamports(1_000 * LAMPORTS_PER_SOL)
    }

    pub fn with_payer_lamports(lamports: u64) -> Self {
        let mut svm = LiteSVM::new();
        let payer = Keypair::new();
        svm.airdrop(&payer.pubkey(), lamports)
            .expect("airdrop payer");
        Self { svm, payer }
    }

    pub fn svm(&self) -> &LiteSVM {
        &self.svm
    }

    pub fn svm_mut(&mut self) -> &mut LiteSVM {
        &mut self.svm
    }

    pub fn payer(&self) -> &Keypair {
        &self.payer
    }

    pub fn payer_pubkey(&self) -> Pubkey {
        self.payer.pubkey()
    }

    pub fn deploy_program(&mut self, program_id: Pubkey, program_bytes: &[u8]) {
        self.svm.add_program(program_id, program_bytes);
    }

    pub fn deploy_program_from_file(
        &mut self,
        program_id: Pubkey,
        path: impl AsRef<Path>,
    ) -> std::io::Result<()> {
        self.svm
            .add_program_from_file(program_id, path)
            .map_err(|err| std::io::Error::other(err.to_string()))
    }

    pub fn airdrop(&mut self, pubkey: &Pubkey, lamports: u64) -> TxOutcome {
        self.svm.airdrop(pubkey, lamports)
    }

    pub fn set_account(&mut self, pubkey: Pubkey, account: Account) {
        self.svm.set_account(pubkey, account).expect("set_account");
    }

    pub fn get_account(&self, pubkey: &Pubkey) -> Option<Account> {
        self.svm.get_account(pubkey)
    }

    pub fn create_account(&mut self, owner: Pubkey, data_len: usize, lamports: u64) -> Keypair {
        let keypair = Keypair::new();
        let lamports = if lamports == 0 {
            self.svm.minimum_balance_for_rent_exemption(data_len)
        } else {
            lamports
        };
        self.set_account(
            keypair.pubkey(),
            Account {
                lamports,
                data: vec![0; data_len],
                owner,
                executable: false,
                rent_epoch: 0,
            },
        );
        keypair
    }

    pub fn create_pda_account(
        &mut self,
        program_id: &Pubkey,
        seeds: &[&[u8]],
        data_len: usize,
        lamports: u64,
    ) -> (Pubkey, u8) {
        let (address, bump) = Pubkey::find_program_address(seeds, program_id);
        let lamports = if lamports == 0 {
            self.svm.minimum_balance_for_rent_exemption(data_len)
        } else {
            lamports
        };
        let mut data = vec![0; data_len];
        if let Some(byte) = data.first_mut() {
            *byte = 1;
        }
        self.set_account(
            address,
            Account {
                lamports,
                data,
                owner: *program_id,
                executable: false,
                rent_epoch: 0,
            },
        );
        (address, bump)
    }

    pub fn create_mint(&mut self, decimals: u8, mint_authority: &Pubkey) -> Keypair {
        let mint = Keypair::new();
        let rent = self
            .svm
            .minimum_balance_for_rent_exemption(spl_token::state::Mint::LEN);
        self.set_account(
            mint.pubkey(),
            Account {
                lamports: rent,
                data: vec![0; spl_token::state::Mint::LEN],
                owner: spl_token::id(),
                executable: false,
                rent_epoch: 0,
            },
        );

        let ix = spl_token::instruction::initialize_mint(
            &spl_token::id(),
            &mint.pubkey(),
            mint_authority,
            None,
            decimals,
        )
        .expect("initialize_mint");
        let outcome = self.execute(&[ix], &[]);
        assert!(
            outcome.succeeded(),
            "initialize_mint failed: {:?}",
            outcome.as_ref().err()
        );
        mint
    }

    pub fn create_ata(&mut self, mint: &Pubkey, owner: &Pubkey) -> Pubkey {
        let ata = get_associated_token_address(owner, mint);
        let ix = spl_associated_token_account::instruction::create_associated_token_account(
            &self.payer.pubkey(),
            owner,
            mint,
            &spl_token::id(),
        );
        let outcome = self.execute(&[ix], &[]);
        assert!(
            outcome.succeeded(),
            "create_ata failed: {:?}",
            outcome.as_ref().err()
        );
        ata
    }

    pub fn warp_to_slot(&mut self, slot: u64) {
        self.svm.warp_to_slot(slot);
    }

    pub fn advance_slots(&mut self, slots: u64) {
        let clock: Clock = self.svm.get_sysvar();
        self.svm.warp_to_slot(clock.slot.saturating_add(slots));
    }

    pub fn set_clock(&mut self, clock: Clock) {
        self.svm.set_sysvar(&clock);
    }

    pub fn clock(&self) -> Clock {
        self.svm.get_sysvar()
    }

    pub fn execute(&mut self, instructions: &[Instruction], signers: &[&Keypair]) -> TxOutcome {
        let mut required = HashSet::from([self.payer.pubkey()]);
        for ix in instructions {
            for meta in &ix.accounts {
                if meta.is_signer {
                    required.insert(meta.pubkey);
                }
            }
        }

        let mut all_signers: Vec<&Keypair> = Vec::with_capacity(1 + signers.len());
        all_signers.push(&self.payer);
        for signer in signers {
            let pubkey = signer.pubkey();
            if pubkey != self.payer.pubkey() && required.contains(&pubkey) {
                all_signers.push(signer);
            }
        }

        self.svm.expire_blockhash();
        let message = Message::new(instructions, Some(&self.payer.pubkey()));
        let tx = Transaction::new(&all_signers, message, self.svm.latest_blockhash());
        self.svm.send_transaction(tx)
    }

    pub fn execute_instruction(&mut self, ix: Instruction, signers: &[&Keypair]) -> TxOutcome {
        self.execute(&[ix], signers)
    }

    pub fn closed_account() -> Account {
        Account {
            lamports: 0,
            data: vec![],
            owner: system_program::id(),
            executable: false,
            rent_epoch: 0,
        }
    }
}
