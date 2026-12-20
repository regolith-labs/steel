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

#[cfg(test)]
mod tests {
    use solana_program::{account_info::AccountInfo, pubkey::Pubkey};

    use super::LamportTransfer;

    #[test]
    #[should_panic(expected = "LamportTransfer::send underflow")]
    fn send_rejects_wrapping_underflow() {
        let program = Pubkey::new_unique();
        let from_key = Pubkey::new_unique();
        let to_key = Pubkey::new_unique();
        let mut from_lamports = 100u64;
        let mut to_lamports = 50u64;
        let mut from_data = [0u8; 0];
        let mut to_data = [0u8; 0];
        let from = AccountInfo::new(
            &from_key,
            false,
            true,
            &mut from_lamports,
            &mut from_data,
            &program,
            false,
            0,
        );
        let to = AccountInfo::new(
            &to_key,
            false,
            true,
            &mut to_lamports,
            &mut to_data,
            &program,
            false,
            0,
        );
        // 2^64 - 50. Wrapping subtraction moves 50 lamports from `to` to `from`
        // and the runtime balance check still passes.
        from.send(u64::MAX - 49, &to);
    }
}
