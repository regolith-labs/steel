use solana_program::{account_info::AccountInfo, program_error::ProgramError};

pub trait LamportTransfer<'a, 'info> {
    fn send(&'a self, lamports: u64, to: &'a AccountInfo<'info>);
    fn collect(&'a self, lamports: u64, from: &'a AccountInfo<'info>) -> Result<(), ProgramError>;
}

impl<'a, 'info> LamportTransfer<'a, 'info> for AccountInfo<'info> {
    #[inline(always)]
    fn send(&'a self, lamports: u64, to: &'a AccountInfo<'info>) {
        // `-=` / `+=` wrap in release builds unless the program sets
        // `overflow-checks`. Wrapping preserves the lamport supply, so the
        // runtime's balance check still passes and `send(2^64 - 50)` moves
        // 50 lamports from `to` back to `self`. Abort instead. Returning
        // `Result` would let callers ignore the error and continue.
        let from_next = self.lamports().checked_sub(lamports).unwrap_or_else(|| {
            panic!("LamportTransfer::send underflow");
        });
        **self.lamports.borrow_mut() = from_next;
        // Apply the credit after the debit so a self-transfer nets to zero.
        let to_next = to.lamports().checked_add(lamports).unwrap_or_else(|| {
            panic!("LamportTransfer::send overflow");
        });
        **to.lamports.borrow_mut() = to_next;
    }

    #[inline(always)]
    fn collect(&'a self, lamports: u64, from: &'a AccountInfo<'info>) -> Result<(), ProgramError> {
        solana_program::program::invoke(
            &solana_program::system_instruction::transfer(from.key, self.key, lamports),
            &[from.clone(), self.clone()],
        )
    }
}
