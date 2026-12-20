use bytemuck::Pod;
use solana_program::{
    account_info::AccountInfo, entrypoint::ProgramResult, instruction::Instruction,
    program_error::ProgramError, pubkey::Pubkey, rent::Rent, sysvar::Sysvar,
};

use crate::{trace, CloseAccount, Discriminator};

/// Invokes a CPI with provided signer seeds and program id.
#[inline(always)]
pub fn invoke_signed<'info>(
    instruction: &Instruction,
    account_infos: &[AccountInfo<'info>],
    program_id: &Pubkey,
    seeds: &[&[u8]],
) -> ProgramResult {
    let bump = Pubkey::find_program_address(seeds, program_id).1;
    invoke_signed_with_bump(instruction, account_infos, seeds, bump)
}

/// Invokes a CPI with the provided signer seeds and bump.
#[inline(always)]
pub fn invoke_signed_with_bump<'info>(
    instruction: &Instruction,
    account_infos: &[AccountInfo<'info>],
    seeds: &[&[u8]],
    bump: u8,
) -> ProgramResult {
    // Combine seeds
    let bump: &[u8] = &[bump];
    let mut combined_seeds = Vec::with_capacity(seeds.len() + 1);
    combined_seeds.extend_from_slice(seeds);
    combined_seeds.push(bump);
    let seeds = combined_seeds.as_slice();

    // Invoke CPI
    solana_program::program::invoke_signed(instruction, account_infos, &[seeds])
}

/// Creates a new account.
#[inline(always)]
pub fn create_account<'a, 'info>(
    from_pubkey: &'a AccountInfo<'info>,
    to_pubkey: &'a AccountInfo<'info>,
    system_program: &'a AccountInfo<'info>,
    space: usize,
    owner: &Pubkey,
) -> ProgramResult {
    let lamports_required = (Rent::get()?).minimum_balance(space);

    solana_program::program::invoke(
        &solana_program::system_instruction::create_account(
            from_pubkey.key,
            to_pubkey.key,
            lamports_required,
            space as u64,
            owner,
        ),
        &[
            from_pubkey.clone(),
            to_pubkey.clone(),
            system_program.clone(),
        ],
    )?;

    Ok(())
}

/// Creates a new program account.
#[inline(always)]
pub fn create_program_account<'a, 'info, T: Discriminator + Pod>(
    target_account: &'a AccountInfo<'info>,
    system_program: &'a AccountInfo<'info>,
    payer: &'a AccountInfo<'info>,
    owner: &Pubkey,
    seeds: &[&[u8]],
) -> ProgramResult {
    create_program_account_with_bump::<T>(
        target_account,
        system_program,
        payer,
        owner,
        seeds,
        Pubkey::find_program_address(seeds, owner).1,
    )
}

/// Creates a new program account with user-provided bump.
#[inline(always)]
pub fn create_program_account_with_bump<'a, 'info, T: Discriminator + Pod>(
    target_account: &'a AccountInfo<'info>,
    system_program: &'a AccountInfo<'info>,
    payer: &'a AccountInfo<'info>,
    owner: &Pubkey,
    seeds: &[&[u8]],
    bump: u8,
) -> ProgramResult {
    // Allocate space.
    allocate_account_with_bump(
        target_account,
        system_program,
        payer,
        8 + std::mem::size_of::<T>(),
        owner,
        seeds,
        bump,
    )?;

    // Set discriminator.
    let mut data = target_account.data.borrow_mut();
    data[0] = T::discriminator();

    Ok(())
}

/// Allocates space for a new program account.
#[inline(always)]
pub fn allocate_account<'a, 'info>(
    target_account: &'a AccountInfo<'info>,
    system_program: &'a AccountInfo<'info>,
    payer: &'a AccountInfo<'info>,
    space: usize,
    owner: &Pubkey,
    seeds: &[&[u8]],
) -> ProgramResult {
    allocate_account_with_bump(
        target_account,
        system_program,
        payer,
        space,
        owner,
        seeds,
        Pubkey::find_program_address(seeds, owner).1,
    )
}

/// Allocates space for a new program account with user-provided bump.
#[inline(always)]
pub fn allocate_account_with_bump<'a, 'info>(
    target_account: &'a AccountInfo<'info>,
    system_program: &'a AccountInfo<'info>,
    payer: &'a AccountInfo<'info>,
    space: usize,
    owner: &Pubkey,
    seeds: &[&[u8]],
    bump: u8,
) -> ProgramResult {
    let pda = Pubkey::find_program_address(seeds, owner);
    if target_account.key.ne(&pda.0) || bump != pda.1 {
        return Err(trace(
            format!(
                "Account has invalid seeds/bump {} != {} or bump {} != {}",
                target_account.key, pda.0, bump, pda.1
            )
            .as_str(),
            ProgramError::InvalidSeeds,
        ));
    }

    // Combine seeds
    let bump: &[u8] = &[bump];
    let mut combined_seeds = Vec::with_capacity(seeds.len() + 1);
    combined_seeds.extend_from_slice(seeds);
    combined_seeds.push(bump);
    let seeds = combined_seeds.as_slice();

    // Allocate space for account
    let rent = Rent::get()?;
    if target_account.lamports().eq(&0) {
        // If balance is zero, create account
        solana_program::program::invoke_signed(
            &solana_program::system_instruction::create_account(
                payer.key,
                target_account.key,
                rent.minimum_balance(space),
                space as u64,
                owner,
            ),
            &[
                payer.clone(),
                target_account.clone(),
                system_program.clone(),
            ],
            &[seeds],
        )?;
    } else {
        // Otherwise, if balance is nonzero:

        // 1) transfer sufficient lamports for rent exemption
        let rent_exempt_balance = rent
            .minimum_balance(space)
            .saturating_sub(target_account.lamports());
        if rent_exempt_balance.gt(&0) {
            solana_program::program::invoke(
                &solana_program::system_instruction::transfer(
                    payer.key,
                    target_account.key,
                    rent_exempt_balance,
                ),
                &[
                    payer.clone(),
                    target_account.clone(),
                    system_program.clone(),
                ],
            )?;
        }

        // 2) allocate space for the account
        solana_program::program::invoke_signed(
            &solana_program::system_instruction::allocate(target_account.key, space as u64),
            &[target_account.clone(), system_program.clone()],
            &[seeds],
        )?;

        // 3) assign our program as the owner
        solana_program::program::invoke_signed(
            &solana_program::system_instruction::assign(target_account.key, owner),
            &[target_account.clone(), system_program.clone()],
            &[seeds],
        )?;
    }

    Ok(())
}

/// Closes an account and returns the remaining rent lamports to the provided recipient.
#[inline(always)]
pub fn close_account<'info>(
    account_info: &AccountInfo<'info>,
    recipient: &AccountInfo<'info>,
) -> ProgramResult {
    account_info.close(recipient)
}

#[cfg(test)]
mod tests {
    use solana_program::{account_info::AccountInfo, program_error::ProgramError, pubkey::Pubkey};

    use super::allocate_account_with_bump;

    #[test]
    fn wrong_bump_is_rejected_for_canonical_pda() {
        let program = Pubkey::new_unique();
        let seeds: &[&[u8]] = &[b"vault"];
        let (pda, bump) = Pubkey::find_program_address(seeds, &program);
        let system = solana_program::system_program::ID;
        let payer_key = Pubkey::new_unique();
        let mut target_lamports = 0u64;
        let mut payer_lamports = 1_000_000u64;
        let mut system_lamports = 1u64;
        let mut target_data = [0u8; 0];
        let mut payer_data = [0u8; 0];
        let mut system_data = [0u8; 0];
        let target = AccountInfo::new(
            &pda,
            false,
            true,
            &mut target_lamports,
            &mut target_data,
            &system,
            false,
            0,
        );
        let payer = AccountInfo::new(
            &payer_key,
            true,
            true,
            &mut payer_lamports,
            &mut payer_data,
            &system,
            false,
            0,
        );
        let system_info = AccountInfo::new(
            &system,
            false,
            false,
            &mut system_lamports,
            &mut system_data,
            &system,
            true,
            0,
        );
        let err = allocate_account_with_bump(
            &target,
            &system_info,
            &payer,
            16,
            &program,
            seeds,
            bump.wrapping_add(1),
        );
        assert_eq!(err.err(), Some(ProgramError::InvalidSeeds));
    }

    #[test]
    fn non_canonical_pda_and_bump_are_rejected() {
        let seeds: &[&[u8]] = &[b"vault"];
        let (program, non_canonical_pda, non_canonical_bump) = (0..256)
            .map(|_| {
                let program = Pubkey::new_unique();
                let (_canonical_pda, bump) = Pubkey::find_program_address(seeds, &program);
                (program, bump)
            })
            .find_map(|(program, bump)| {
                (0..bump).rev().find_map(|b| {
                    let bump_seed = [b];
                    let mut seeds_with_bump = Vec::with_capacity(seeds.len() + 1);
                    seeds_with_bump.extend_from_slice(seeds);
                    seeds_with_bump.push(&bump_seed);
                    Pubkey::create_program_address(&seeds_with_bump, &program)
                        .ok()
                        .map(|pda| (program, pda, b))
                })
            })
            .expect("expected a non-canonical PDA for some program id");

        let system = solana_program::system_program::ID;
        let payer_key = Pubkey::new_unique();
        let mut target_lamports = 0u64;
        let mut payer_lamports = 1_000_000u64;
        let mut system_lamports = 1u64;
        let mut target_data = [0u8; 0];
        let mut payer_data = [0u8; 0];
        let mut system_data = [0u8; 0];
        let target = AccountInfo::new(
            &non_canonical_pda,
            false,
            true,
            &mut target_lamports,
            &mut target_data,
            &system,
            false,
            0,
        );
        let payer = AccountInfo::new(
            &payer_key,
            true,
            true,
            &mut payer_lamports,
            &mut payer_data,
            &system,
            false,
            0,
        );
        let system_info = AccountInfo::new(
            &system,
            false,
            false,
            &mut system_lamports,
            &mut system_data,
            &system,
            true,
            0,
        );
        let err = allocate_account_with_bump(
            &target,
            &system_info,
            &payer,
            16,
            &program,
            seeds,
            non_canonical_bump,
        );
        assert_eq!(err.err(), Some(ProgramError::InvalidSeeds));
    }
}
