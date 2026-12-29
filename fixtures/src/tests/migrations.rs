use super::*;
use mierkhat_migration::{MigrationClient, MigrationIntent, MigrationProfile};
use soroban_sdk::testutils::Events;
use soroban_sdk::{vec, Symbol, TryFromVal, Val};
const MIGRATION: &[u8] =
    include_bytes!("../../../target/wasm32v1-none/release/mierkhat_migration.wasm");

fn setup(multi_destination: bool) -> (Fixture, Address, Address, MigrationIntent) {
    setup_with_destination_reserve(multi_destination, 10_000_000_000)
}
fn setup_with_destination_reserve(
    multi_destination: bool,
    destination_reserve: i128,
) -> (Fixture, Address, Address, MigrationIntent) {
    let f = fixture(if multi_destination {
        FixtureCase::TwoAssetsWithSeparateSettlement
    } else {
        FixtureCase::OneAssetWithSeparateSettlement
    });
    let e = &f.env;
    e.mock_all_auths();
    let admin = Address::generate(e);
    let extra = e
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    token::StellarAssetClient::new(e, &extra).mint(&f.owner, &1_000_000_000_000);
    router::Client::new(e, &f.profile.router.address).add_liquidity(
        &f.settlement,
        &extra,
        &100_000_000_000,
        &100_000_000_000,
        &1,
        &1,
        &f.owner,
        &2000,
    );
    let assets = if multi_destination {
        vec![e, f.assets.get(0).unwrap(), extra]
    } else {
        vec![e, f.settlement.clone()]
    };
    let configs = assets
        .iter()
        .map(|a| vault::AssetStrategySet {
            address: a,
            strategies: vec![e],
        })
        .collect::<std::vec::Vec<_>>();
    let destination = e.register(
        vault::WASM,
        (
            Vec::from_slice(e, &configs),
            Map::from_array(
                e,
                [
                    (0u32, admin.clone()),
                    (1, admin.clone()),
                    (2, admin.clone()),
                    (3, admin.clone()),
                ],
            ),
            0u32,
            admin,
            0u32,
            f.profile.router.address.clone(),
            Map::from_array(
                e,
                [
                    (
                        String::from_str(e, "name"),
                        String::from_str(e, "Destination"),
                    ),
                    (String::from_str(e, "symbol"), String::from_str(e, "DST")),
                ],
            ),
            false,
        ),
    );
    let amounts = assets
        .iter()
        .map(|_| destination_reserve)
        .collect::<std::vec::Vec<_>>();
    let top_up = destination_reserve.saturating_sub(800_000_000_000);
    if top_up > 0 {
        for asset in assets.iter() {
            token::StellarAssetClient::new(e, &asset).mint(&f.owner, &top_up);
        }
    }
    vault::Client::new(e, &destination).deposit(
        &Vec::from_slice(e, &amounts),
        &Vec::from_slice(e, &amounts),
        &f.owner,
        &false,
    );
    let routes = assets
        .iter()
        .map(|a| mierkhat_migration::AssetRoute {
            asset: a.clone(),
            pair: if a == f.settlement {
                vec![e]
            } else {
                let pair_address = router::Client::new(e, &f.profile.router.address)
                    .router_pair_for(&a, &f.settlement);
                let p = pin(e, &pair_address, pair::WASM);
                vec![
                    e,
                    mierkhat_migration::CodePin {
                        address: p.address,
                        wasm_hash: p.wasm_hash,
                    },
                ]
            },
        })
        .collect::<std::vec::Vec<_>>();
    // Convert identical ABI structures through XDR values, without linking either executable.
    let value: Val = f.profile.clone().into_val(e);
    let source = mierkhat_migration::RouteProfile::try_from_val(e, &value).unwrap();
    let dest_pin = pin(e, &destination, vault::WASM);
    let profile = MigrationProfile {
        source,
        destination: mierkhat_migration::CodePin {
            address: dest_pin.address,
            wasm_hash: dest_pin.wasm_hash,
        },
        destination_assets: Vec::from_slice(e, &routes),
    };
    let guard = e.register(MIGRATION, (profile,));
    let value: Val = f.intent.clone().into_val(e);
    let mut exit = mierkhat_migration::ExitIntent::try_from_val(e, &value).unwrap();
    exit.guard = guard.clone();
    exit.profile_hash = MigrationClient::new(e, &guard).profile_hash();
    let draft = MigrationIntent {
        exit,
        convert_inputs: if multi_destination {
            vec![e, 400_000_000, 400_000_000]
        } else {
            vec![e, 0]
        },
        min_deposit: if multi_destination {
            vec![e, 1, 1]
        } else {
            vec![e, 1]
        },
        min_destination_shares: 1,
    };
    e.mock_auths(&[]);
    (f, destination, guard, draft)
}

fn setup_direct_conversion_destination() -> (Fixture, Address, Address, MigrationIntent) {
    let f = fixture(FixtureCase::TwoAssetsWithSeparateSettlement);
    let e = &f.env;
    e.mock_all_auths();
    let admin = Address::generate(e);
    let assets = f.assets.clone();
    let configs = assets
        .iter()
        .map(|a| vault::AssetStrategySet {
            address: a,
            strategies: vec![e],
        })
        .collect::<std::vec::Vec<_>>();
    let destination = e.register(
        vault::WASM,
        (
            Vec::from_slice(e, &configs),
            Map::from_array(
                e,
                [
                    (0u32, admin.clone()),
                    (1, admin.clone()),
                    (2, admin.clone()),
                    (3, admin.clone()),
                ],
            ),
            0u32,
            admin,
            0u32,
            f.profile.router.address.clone(),
            Map::from_array(
                e,
                [
                    (
                        String::from_str(e, "name"),
                        String::from_str(e, "Destination"),
                    ),
                    (String::from_str(e, "symbol"), String::from_str(e, "DST")),
                ],
            ),
            false,
        ),
    );
    let amounts = assets
        .iter()
        .map(|_| 10_000_000_000i128)
        .collect::<std::vec::Vec<_>>();
    let amounts = Vec::from_slice(e, &amounts);
    vault::Client::new(e, &destination).deposit(&amounts, &amounts, &f.owner, &false);
    let routes = assets
        .iter()
        .map(|a| {
            let pair_address = router::Client::new(e, &f.profile.router.address)
                .router_pair_for(&a, &f.settlement);
            let p = pin(e, &pair_address, pair::WASM);
            mierkhat_migration::AssetRoute {
                asset: a,
                pair: vec![
                    e,
                    mierkhat_migration::CodePin {
                        address: p.address,
                        wasm_hash: p.wasm_hash,
                    },
                ],
            }
        })
        .collect::<std::vec::Vec<_>>();
    let value: Val = f.profile.clone().into_val(e);
    let source = mierkhat_migration::RouteProfile::try_from_val(e, &value).unwrap();
    let dest_pin = pin(e, &destination, vault::WASM);
    let profile = MigrationProfile {
        source,
        destination: mierkhat_migration::CodePin {
            address: dest_pin.address,
            wasm_hash: dest_pin.wasm_hash,
        },
        destination_assets: Vec::from_slice(e, &routes),
    };
    let guard = e.register(MIGRATION, (profile,));
    let value: Val = f.intent.clone().into_val(e);
    let mut exit = mierkhat_migration::ExitIntent::try_from_val(e, &value).unwrap();
    exit.guard = guard.clone();
    exit.profile_hash = MigrationClient::new(e, &guard).profile_hash();
    let draft = MigrationIntent {
        exit,
        convert_inputs: vec![e, 400_000_000, 100_000_000],
        min_deposit: vec![e, 1, 1],
        min_destination_shares: 1,
    };
    e.mock_auths(&[]);
    (f, destination, guard, draft)
}

fn auth(f: &Fixture, guard: &Address, draft: &MigrationIntent) {
    f.env.mock_auths(&[MockAuth {
        address: &f.owner,
        invoke: &MockAuthInvoke {
            contract: guard,
            fn_name: "execute_migration",
            args: (draft.clone(),).into_val(&f.env),
            sub_invokes: &[MockAuthInvoke {
                contract: &f.vault,
                fn_name: "transfer",
                args: (f.owner.clone(), guard.clone(), draft.exit.shares).into_val(&f.env),
                sub_invokes: &[],
            }],
        },
    }]);
}
#[test]
fn direct_conversion_reconciles_receipt_with_destination_deltas() {
    let (f, destination, guard, draft) = setup_direct_conversion_destination();
    let e = &f.env;
    let profile = MigrationClient::new(e, &guard).profile();
    let destination_assets: std::vec::Vec<Address> = profile
        .destination_assets
        .iter()
        .map(|route| route.asset)
        .collect();
    let first_asset = f.assets.get(0).unwrap();
    let second_asset = f.assets.get(1).unwrap();
    let expected_destination = std::vec![first_asset.clone(), second_asset.clone()];
    assert_eq!(destination_assets, expected_destination);
    let refund_assets = std::vec![first_asset, second_asset, f.settlement.clone()];
    assert_eq!(refund_assets.len(), 3);
    assert_eq!(destination_assets.len(), 2);

    let destination_before: std::vec::Vec<i128> = destination_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&destination))
        .collect();
    let owner_before: std::vec::Vec<i128> = refund_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&f.owner))
        .collect();
    let guard_before: std::vec::Vec<i128> = refund_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&guard))
        .collect();
    let source_shares_before = token::Client::new(e, &f.vault).balance(&f.owner);
    let destination_shares_before = token::Client::new(e, &destination).balance(&f.owner);
    assert_eq!(destination_before, std::vec![10_000_000_000, 10_000_000_000]);
    assert_eq!(owner_before, std::vec![880_000_000_000, 880_000_000_000, 800_000_000_000]);
    assert_eq!(guard_before, std::vec![0, 0, 0]);
    assert_eq!(source_shares_before, 20_000_000_000);
    assert_eq!(destination_shares_before, 20_000_000_000);

    auth(&f, &guard, &draft);
    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);

    assert_eq!(receipt.destination, destination);
    assert_eq!(receipt.owner, f.owner);
    assert_eq!(receipt.refund_assets, Vec::from_slice(e, &refund_assets));
    assert_eq!(receipt.deposited, vec![e, 100_597_194, 100_597_194]);
    assert_eq!(receipt.converted, vec![e, 401_184_060, 100_597_194]);
    assert_eq!(receipt.refunds, vec![e, 300_586_866, 0, 492_054_606]);
    assert_eq!(receipt.destination_shares, 201_194_388);
    assert_eq!(receipt.shares_spent, 1_000_000_000);
    assert_eq!(receipt.received, 992_054_606);
    assert_eq!(receipt.ledger, 100);
    assert_eq!(receipt.timestamp, 1_000);

    for (index, asset) in destination_assets.iter().enumerate() {
        let deposited = receipt.deposited.get(index as u32).unwrap();
        let converted = receipt.converted.get(index as u32).unwrap();
        let refund_index = receipt.refund_assets.first_index_of(asset).unwrap();
        let refund = receipt.refunds.get(refund_index).unwrap();
        assert_eq!(
            token::Client::new(e, asset).balance(&destination)
                - destination_before.get(index).unwrap(),
            deposited,
            "destination token delta must equal the deposited receipt quantity"
        );
        assert_eq!(converted, deposited + refund);
    }
    for (index, asset) in refund_assets.iter().enumerate() {
        let refund = receipt.refunds.get(index as u32).unwrap();
        assert_eq!(
            token::Client::new(e, asset).balance(&f.owner)
                - owner_before.get(index).unwrap(),
            refund,
            "owner token delta must equal the recorded refund"
        );
        assert_eq!(
            token::Client::new(e, asset).balance(&guard),
            guard_before.get(index).unwrap(),
            "migration executable must return to its starting token balances"
        );
    }
    assert_eq!(
        source_shares_before - token::Client::new(e, &f.vault).balance(&f.owner),
        receipt.shares_spent
    );
    assert_eq!(
        token::Client::new(e, &destination).balance(&f.owner) - destination_shares_before,
        receipt.destination_shares
    );
}

#[test]
fn extend_life_preserves_migration_profile_digest_and_balances() {
    let (f, destination, guard, _draft) = setup_direct_conversion_destination();
    let e = &f.env;
    let client = MigrationClient::new(e, &guard);
    let profile = client.profile();
    let profile_hash = client.profile_hash();
    let destination_assets = vault::Client::new(e, &destination).get_assets();
    let destination_assets_len = destination_assets.len();
    let destination_asset_addresses: std::vec::Vec<Address> = destination_assets
        .iter()
        .map(|asset| asset.address)
        .collect();
    let destination_asset_strategies: std::vec::Vec<u32> = destination_assets
        .iter()
        .map(|asset| asset.strategies.len())
        .collect();
    let baseline = fixture_state(&f, &destination, &guard);

    let instance_ttl = e
        .as_contract(&guard, || e.storage().instance().get_ttl());
    assert!(instance_ttl > 1);
    e.ledger()
        .with_mut(|ledger| ledger.sequence_number += instance_ttl - 2);
    let instance_ttl_before = e
        .as_contract(&guard, || e.storage().instance().get_ttl());

    let unrelated = mierkhat_migration::Key::Used(
        f.owner.clone(),
        BytesN::from_array(e, &[8; 32]),
    );
    e.as_contract(&guard, || {
        e.storage().temporary().set(&unrelated, &true);
    });
    let unrelated_ttl = e
        .as_contract(&guard, || e.storage().temporary().get_ttl(&unrelated));

    for _ in 0..3 {
        client.extend_life();
        let instance_ttl_after = e
            .as_contract(&guard, || e.storage().instance().get_ttl());
        assert!(instance_ttl_after > instance_ttl_before);
        assert_eq!(client.profile(), profile);
        assert_eq!(client.profile_hash(), profile_hash);
        let assets_after = vault::Client::new(e, &destination).get_assets();
        assert_eq!(assets_after.len(), destination_assets_len);
        assert_eq!(
            assets_after
                .iter()
                .map(|asset| asset.address)
                .collect::<std::vec::Vec<_>>(),
            destination_asset_addresses
        );
        assert_eq!(
            assets_after
                .iter()
                .map(|asset| asset.strategies.len())
                .collect::<std::vec::Vec<_>>(),
            destination_asset_strategies
        );
        assert_eq!(fixture_state(&f, &destination, &guard), baseline);
        e.as_contract(&guard, || {
            assert_eq!(e.storage().temporary().get(&unrelated), Some(true));
            assert_eq!(
                e.storage().temporary().get_ttl(&unrelated),
                unrelated_ttl
            );
        });
    }
}

#[test]
fn migration_receipt_cross_language_host_fixture() {
    use soroban_sdk::xdr::ToXdr;

    let (f, destination, guard, draft) = setup_direct_conversion_destination();
    let e = &f.env;
    let profile = MigrationClient::new(e, &guard).profile();
    let destination_assets: std::vec::Vec<Address> = profile
        .destination_assets
        .iter()
        .map(|route| route.asset)
        .collect();
    let refund_assets = std::vec![
        f.assets.get(0).unwrap(),
        f.assets.get(1).unwrap(),
        f.settlement.clone(),
    ];
    assert_eq!(
        destination_assets,
        std::vec![f.assets.get(0).unwrap(), f.assets.get(1).unwrap()]
    );
    let destination_before: std::vec::Vec<i128> = destination_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&destination))
        .collect();
    let owner_before: std::vec::Vec<i128> = refund_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&f.owner))
        .collect();
    let guard_before: std::vec::Vec<i128> = refund_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&guard))
        .collect();
    let source_shares_before = token::Client::new(e, &f.vault).balance(&f.owner);
    let destination_shares_before = token::Client::new(e, &destination).balance(&f.owner);

    auth(&f, &guard, &draft);
    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);

    let destination_after: std::vec::Vec<i128> = destination_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&destination))
        .collect();
    let owner_after: std::vec::Vec<i128> = refund_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&f.owner))
        .collect();
    let guard_after: std::vec::Vec<i128> = refund_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&guard))
        .collect();
    let source_shares_after = token::Client::new(e, &f.vault).balance(&f.owner);
    let destination_shares_after = token::Client::new(e, &destination).balance(&f.owner);
    assert_eq!(destination_before, std::vec![10_000_000_000, 10_000_000_000]);
    assert_eq!(destination_after, std::vec![10_100_597_194, 10_100_597_194]);
    assert_eq!(owner_before, std::vec![880_000_000_000, 880_000_000_000, 800_000_000_000]);
    assert_eq!(owner_after, std::vec![880_300_586_866, 880_000_000_000, 800_492_054_606]);
    assert_eq!(guard_before, std::vec![0, 0, 0]);
    assert_eq!(guard_after, std::vec![0, 0, 0]);
    assert_eq!(source_shares_before, 20_000_000_000);
    assert_eq!(source_shares_after, 19_000_000_000);
    assert_eq!(destination_shares_before, 20_000_000_000);
    assert_eq!(destination_shares_after, 20_201_194_388);
    assert_eq!(receipt.refunds, vec![e, 300_586_866, 0, 492_054_606]);
    assert_eq!(receipt.converted, vec![e, 401_184_060, 100_597_194]);
    assert_eq!(receipt.deposited, vec![e, 100_597_194, 100_597_194]);
    assert_eq!(receipt.destination_shares, 201_194_388);
    assert_eq!(receipt.received, 992_054_606);
    assert_eq!(receipt.withdrawn, vec![e, 500_000_000, 500_000_000]);
    assert_eq!(receipt.swapped_out, vec![e, 496_027_303, 496_027_303]);

    let hex = |bytes: soroban_sdk::Bytes| -> std::string::String {
        bytes.iter().map(|b| std::format!("{b:02x}")).collect()
    };
    let json_ints = |values: &[i128]| -> std::string::String {
        values
            .iter()
            .map(|value| value.to_string())
            .collect::<std::vec::Vec<_>>()
            .join(", ")
    };
    let rustc = std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .expect("rustc --version")
        .stdout;
    let rustc = std::string::String::from_utf8(rustc).unwrap();
    let rustc = rustc.split_whitespace().nth(1).expect("rustc version");
    let soroban_sdk = include_str!("../../../Cargo.lock")
        .split("[[package]]")
        .find(|package| package.lines().any(|line| line == "name = \"soroban-sdk\""))
        .and_then(|package| {
            package
                .lines()
                .find_map(|line| line.strip_prefix("version = "))
        })
        .expect("soroban-sdk version in Cargo.lock")
        .trim_matches('"');
    let migration_wasm: std::string::String = e
        .crypto()
        .sha256(&soroban_sdk::Bytes::from_slice(e, MIGRATION))
        .to_array()
        .iter()
        .map(|b| std::format!("{b:02x}"))
        .collect();
    let source_assets = Vec::from_slice(
        e,
        &std::vec![f.assets.get(0).unwrap(), f.assets.get(1).unwrap()],
    );
    let settlement_assets = Vec::from_slice(e, &std::vec![f.settlement.clone()]);
    let dest_assets = Vec::from_slice(e, &destination_assets);
    let refunds = Vec::from_slice(e, &refund_assets);
    let nonzero: std::vec::Vec<u32> = receipt
        .refunds
        .iter()
        .enumerate()
        .filter_map(|(index, amount)| (amount > 0).then_some(index as u32))
        .collect();
    let converted_values: std::vec::Vec<i128> = receipt.converted.iter().collect();
    let deposited_values: std::vec::Vec<i128> = receipt.deposited.iter().collect();
    let refund_values: std::vec::Vec<i128> = receipt.refunds.iter().collect();
    let swapped_values: std::vec::Vec<i128> = receipt.swapped_out.iter().collect();
    let withdrawn_values: std::vec::Vec<i128> = receipt.withdrawn.iter().collect();
    let convert_input_values: std::vec::Vec<i128> = draft.convert_inputs.iter().collect();
    let output = std::format!(
        "{{\n  \"kind\": \"host-generated migration receipt fixture with multiple refunds, not a signed ledger transaction\",\n  \"profile_xdr_hex\": \"{}\",\n  \"intent_xdr_hex\": \"{}\",\n  \"receipt_xdr_hex\": \"{}\",\n  \"expected_quantities\": {{\n    \"converted\": [{}],\n    \"deposited\": [{}],\n    \"destination_shares\": {},\n    \"received\": {},\n    \"refunds\": [{}],\n    \"shares_spent\": {},\n    \"swapped_out\": [{}],\n    \"withdrawn\": [{}],\n    \"ledger\": {},\n    \"timestamp\": {}\n  }},\n  \"accounting\": {{\n    \"source_assets_xdr_hex\": \"{}\",\n    \"settlement_asset_xdr_hex\": \"{}\",\n    \"destination_assets_xdr_hex\": \"{}\",\n    \"refund_assets_xdr_hex\": \"{}\",\n    \"convert_inputs\": [{}],\n    \"destination_asset_balances_before\": [{}],\n    \"destination_asset_balances_after\": [{}],\n    \"owner_asset_balances_before\": [{}],\n    \"owner_asset_balances_after\": [{}],\n    \"guard_asset_balances_before\": [{}],\n    \"guard_asset_balances_after\": [{}],\n    \"source_shares_before\": {},\n    \"source_shares_after\": {},\n    \"destination_shares_before\": {},\n    \"destination_shares_after\": {},\n    \"nonzero_refund_indices\": [{}]\n  }},\n  \"provenance\": {{\n    \"schema\": 1,\n    \"generator\": \"fixtures/src/tests/migrations.rs::migration_receipt_cross_language_host_fixture\",\n    \"toolchain\": {{\n      \"rustc\": \"{}\",\n      \"soroban_sdk\": \"{}\"\n    }},\n    \"fixture_scope\": {{\n      \"execution\": \"soroban host with mocked owner authorization\",\n      \"signed_ledger_transaction\": false,\n      \"source_assets\": 2,\n      \"destination_assets\": 2,\n      \"refund_assets\": 3,\n      \"migration_wasm_sha256\": \"{}\"\n    }}\n  }}\n}}\n",
        hex(profile.clone().to_xdr(e)),
        hex(draft.clone().to_xdr(e)),
        hex(receipt.clone().to_xdr(e)),
        json_ints(&converted_values),
        json_ints(&deposited_values),
        receipt.destination_shares,
        receipt.received,
        json_ints(&refund_values),
        receipt.shares_spent,
        json_ints(&swapped_values),
        json_ints(&withdrawn_values),
        receipt.ledger,
        receipt.timestamp,
        hex(source_assets.to_xdr(e)),
        hex(settlement_assets.to_xdr(e)),
        hex(dest_assets.to_xdr(e)),
        hex(refunds.to_xdr(e)),
        json_ints(&convert_input_values),
        json_ints(&destination_before),
        json_ints(&destination_after),
        json_ints(&owner_before),
        json_ints(&owner_after),
        json_ints(&guard_before),
        json_ints(&guard_after),
        source_shares_before,
        source_shares_after,
        destination_shares_before,
        destination_shares_after,
        nonzero.iter().map(|index| index.to_string()).collect::<std::vec::Vec<_>>().join(", "),
        rustc,
        soroban_sdk,
        migration_wasm,
    );
    let regenerate = std::env::var("MIERKHAT_REGENERATE_HOST_FIXTURE").as_deref() == Ok("1");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let path = if regenerate {
        root.join("evidence/migration-host-fixture.json")
    } else {
        std::fs::create_dir_all(root.join(".tooling")).unwrap();
        root.join(".tooling/migration-host-fixture.json")
    };
    std::fs::write(path, output).unwrap();
}

#[test]
fn full_balance_migration_spends_all_source_shares_and_credits_receipt_delta() {
    let (f, destination, guard, mut draft) = setup(true);
    let e = &f.env;
    let source_balance_before = token::Client::new(e, &f.vault).balance(&f.owner);
    let destination_balance_before = token::Client::new(e, &destination).balance(&f.owner);
    draft.exit.shares = source_balance_before;
    auth(&f, &guard, &draft);

    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
    let source_balance_after = token::Client::new(e, &f.vault).balance(&f.owner);
    let destination_balance_after = token::Client::new(e, &destination).balance(&f.owner);

    assert_eq!(receipt.destination, destination);
    assert_eq!(receipt.owner, f.owner);
    assert_eq!(receipt.shares_spent, source_balance_before);
    assert_eq!(source_balance_after, 0);
    assert_eq!(
        destination_balance_after - destination_balance_before,
        receipt.destination_shares
    );
    assert!(receipt.destination_shares > 0);
}

#[test]
fn partial_migrations_preserve_remainders_and_refund_every_asset() {
    for multi in [false, true] {
        let (f, destination, guard, draft) = setup(multi);
        let e = &f.env;
        let before = token::Client::new(e, &f.vault).balance(&f.owner);
        let dest_before = token::Client::new(e, &destination).balance(&f.owner);
        // Donations include source and destination shares as well as tracked SAC assets.
        let tokens = vec![
            e,
            f.assets.get(0).unwrap(),
            f.settlement.clone(),
            f.vault.clone(),
            destination.clone(),
        ];
        for token_address in tokens.iter() {
            token::Client::new(e, &token_address)
                .mock_auths(&[MockAuth {
                    address: &f.owner,
                    invoke: &MockAuthInvoke {
                        contract: &token_address,
                        fn_name: "transfer",
                        args: (f.owner.clone(), guard.clone(), 12345i128).into_val(e),
                        sub_invokes: &[],
                    },
                }])
                .transfer(&f.owner, &guard, &12345);
        }
        auth(&f, &guard, &draft);
        let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
        assert_eq!(
            token::Client::new(e, &f.vault).balance(&f.owner),
            before - 12345 - draft.exit.shares
        );
        assert_eq!(
            token::Client::new(e, &destination).balance(&f.owner),
            dest_before - 12345 + receipt.destination_shares
        );
        assert!(receipt.destination_shares > 0 && before - draft.exit.shares > 0);
        for token_address in tokens.iter() {
            assert_eq!(token::Client::new(e, &token_address).balance(&guard), 12345);
        }
        assert!(MigrationClient::new(e, &guard)
            .try_execute_migration(&draft)
            .is_err());
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct MigrationFixtureState {
    source_shares: i128,
    destination_shares: i128,
    destination_asset_balances: std::vec::Vec<i128>,
    owner_assets: std::vec::Vec<i128>,
    guard_assets: std::vec::Vec<i128>,
}

fn tracked_tokens(f: &Fixture, destination: &Address) -> std::vec::Vec<Address> {
    let mut candidates = std::vec![f.vault.clone(), destination.clone(), f.settlement.clone(),];
    for asset in f.assets.iter() {
        candidates.push(asset);
    }
    for set in vault::Client::new(&f.env, destination).get_assets().iter() {
        candidates.push(set.address);
    }
    let mut tokens = std::vec::Vec::new();
    for token_address in candidates {
        if !tokens.contains(&token_address) {
            tokens.push(token_address);
        }
    }
    tokens
}

fn fixture_state(f: &Fixture, destination: &Address, guard: &Address) -> MigrationFixtureState {
    let e = &f.env;
    let tokens = tracked_tokens(f, destination);
    MigrationFixtureState {
        source_shares: token::Client::new(e, &f.vault).balance(&f.owner),
        destination_shares: token::Client::new(e, destination).balance(&f.owner),
        destination_asset_balances: vault::Client::new(e, destination)
            .get_assets()
            .iter()
            .map(|set| token::Client::new(e, &set.address).balance(destination))
            .collect(),
        owner_assets: tokens
            .iter()
            .map(|asset| token::Client::new(e, asset).balance(&f.owner))
            .collect(),
        guard_assets: tokens
            .iter()
            .map(|asset| token::Client::new(e, asset).balance(guard))
            .collect(),
    }
}

#[test]
fn donated_destination_shares_stay_at_guard_when_migration_mints_to_owner() {
    let (f, destination, guard, draft) = setup(true);
    let e = &f.env;
    let destination_token = token::Client::new(e, &destination);
    let owner_shares_before_donation = destination_token.balance(&f.owner);
    let guard_shares_before_donation = destination_token.balance(&guard);
    let donation = 12_345;

    destination_token
        .mock_auths(&[MockAuth {
            address: &f.owner,
            invoke: &MockAuthInvoke {
                contract: &destination,
                fn_name: "transfer",
                args: (f.owner.clone(), guard.clone(), donation).into_val(e),
                sub_invokes: &[],
            },
        }])
        .transfer(&f.owner, &guard, &donation);

    let baseline = fixture_state(&f, &destination, &guard);
    assert_eq!(
        destination_token.balance(&f.owner),
        owner_shares_before_donation - donation
    );
    assert_eq!(
        destination_token.balance(&guard),
        guard_shares_before_donation + donation
    );

    auth(&f, &guard, &draft);
    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
    let committed = fixture_state(&f, &destination, &guard);

    assert_eq!(receipt.destination, destination);
    assert_eq!(receipt.owner, f.owner);
    assert_eq!(receipt.shares_spent, draft.exit.shares);
    assert!(receipt.destination_shares > 0);
    assert_eq!(
        committed.source_shares,
        baseline.source_shares - receipt.shares_spent
    );
    assert_eq!(
        committed.destination_shares,
        baseline.destination_shares + receipt.destination_shares
    );
    assert_eq!(
        destination_token.balance(&guard),
        guard_shares_before_donation + donation
    );
    assert_eq!(committed.guard_assets, baseline.guard_assets);
}

fn intent_reserved(f: &Fixture, guard: &Address, draft: &MigrationIntent) -> bool {
    f.env.as_contract(guard, || {
        f.env
            .storage()
            .temporary()
            .has(&mierkhat_migration::Key::Used(
                draft.exit.owner.clone(),
                draft.exit.intent_id.clone(),
            ))
    })
}

fn migration_event_count(f: &Fixture, guard: &Address) -> usize {
    let guard_address: soroban_sdk::xdr::ScAddress = guard.into();
    let guard_id = match guard_address {
        soroban_sdk::xdr::ScAddress::Contract(id) => id,
        _ => panic!("guard is a contract address"),
    };
    f.env
        .to_snapshot()
        .events
        .0
        .iter()
        .filter(|snapshot| !snapshot.failed_call)
        .filter(|snapshot| snapshot.event.contract_id == Some(guard_id.clone()))
        .filter(|snapshot| {
            let soroban_sdk::xdr::ContractEventBody::V0(body) = &snapshot.event.body;
            matches!(
                body.topics.first(),
                Some(soroban_sdk::xdr::ScVal::Symbol(topic))
                    if topic.0.as_slice() == b"migrate_v1"
            )
        })
        .count()
}

#[test]
fn destination_asset_minima_are_enforced_independently() {
    let expected_deposits = {
        let (f, _, guard, draft) = setup(true);
        auth(&f, &guard, &draft);
        let reference_receipt = MigrationClient::new(&f.env, &guard).execute_migration(&draft);
        assert_eq!(reference_receipt.deposited.len(), 2);
        [
            reference_receipt.deposited.get(0).unwrap(),
            reference_receipt.deposited.get(1).unwrap(),
        ]
    };

    for slot in 0..2 {
        let minimum = expected_deposits[slot];
        let (f, destination, guard, mut draft) = setup(true);
        let destination_assets: std::vec::Vec<Address> = MigrationClient::new(&f.env, &guard)
            .profile()
            .destination_assets
            .iter()
            .map(|route| route.asset)
            .collect();
        draft.min_deposit.set(slot as u32, minimum);
        let baseline = fixture_state(&f, &destination, &guard);
        let destination_asset_baseline = baseline.destination_asset_balances.clone();

        auth(&f, &guard, &draft);
        let committed_receipt = MigrationClient::new(&f.env, &guard).execute_migration(&draft);
        let committed = fixture_state(&f, &destination, &guard);

        assert_eq!(committed_receipt.deposited.get(slot as u32), Some(minimum));
        assert_eq!(
            committed.source_shares,
            baseline.source_shares - committed_receipt.shares_spent
        );
        assert_eq!(
            committed.destination_shares,
            baseline.destination_shares + committed_receipt.destination_shares
        );
        assert_eq!(
            committed_receipt.destination_shares,
            committed.destination_shares - baseline.destination_shares
        );
        assert_eq!(
            committed_receipt.refund_assets,
            Vec::from_slice(&f.env, &tracked_tokens(&f, &destination))
        );
        assert_eq!(committed_receipt.refunds.len(), baseline.owner_assets.len());
        for (index, asset) in destination_assets.iter().enumerate() {
            let deposited = committed_receipt.deposited.get(index as u32).unwrap();
            assert_eq!(
                committed.destination_asset_balances[index],
                destination_asset_baseline[index] + deposited
            );
        }
        for index in 0..baseline.owner_assets.len() {
            let refund = committed_receipt.refunds.get(index as u32).unwrap();
            assert_eq!(
                committed.owner_assets[index],
                baseline.owner_assets[index] + refund
            );
            assert_eq!(committed.guard_assets[index], baseline.guard_assets[index]);
        }

        let (f, destination, guard, mut failing) = setup(true);
        failing
            .min_deposit
            .set(slot as u32, expected_deposits[slot] + 1);
        let failure_baseline = fixture_state(&f, &destination, &guard);
        let ledger_before = f.env.to_snapshot().ledger;
        let events_before = migration_event_count(&f, &guard);
        auth(&f, &guard, &failing);

        let failure = MigrationClient::new(&f.env, &guard).try_execute_migration(&failing);
        assert!(
            failure.is_err(),
            "one-unit deposit shortfall must be rejected"
        );
        let rollback_evidence = fixture_state(&f, &destination, &guard);
        assert_eq!(failure_baseline, rollback_evidence);
        assert_eq!(ledger_before, f.env.to_snapshot().ledger);
        assert!(!intent_reserved(&f, &guard, &failing));
        assert_eq!(events_before, migration_event_count(&f, &guard));
    }
}

#[test]
fn failed_migration_leaves_original_intent_balances_and_receipt_unconsumed() {
    let (f, destination, guard, original) = setup(true);
    let baseline = fixture_state(&f, &destination, &guard);
    let mut failing = original.clone();
    // Bound the failure to the fixture's destination state: unreachable signed minimum.
    failing.min_destination_shares = baseline.destination_shares + 1;
    auth(&f, &guard, &failing);
    let ledger_before = f.env.to_snapshot().ledger;
    let events_before = migration_event_count(&f, &guard);

    let failure = MigrationClient::new(&f.env, &guard).try_execute_migration(&failing);
    assert_eq!(
        failure,
        Err(Ok(soroban_sdk::Error::from_contract_error(1012)))
    );
    let rollback_evidence = f.env.to_snapshot().ledger;
    assert_eq!(ledger_before, rollback_evidence);
    assert_eq!(baseline, fixture_state(&f, &destination, &guard));
    assert!(!intent_reserved(&f, &guard, &failing));
    assert_eq!(events_before, migration_event_count(&f, &guard));

    // The original intent is untouched and still executable on this fixture.
    auth(&f, &guard, &original);
    let receipt = MigrationClient::new(&f.env, &guard).execute_migration(&original);
    let events_after_success = migration_event_count(&f, &guard);
    let committed_state = fixture_state(&f, &destination, &guard);
    assert_eq!(receipt.intent_id, original.exit.intent_id);
    assert_eq!(receipt.shares_spent, original.exit.shares);
    assert_eq!(
        committed_state.source_shares,
        baseline.source_shares - original.exit.shares
    );
    assert_eq!(
        committed_state.destination_shares,
        baseline.destination_shares + receipt.destination_shares
    );
    assert_eq!(committed_state.guard_assets, baseline.guard_assets);
    assert!(intent_reserved(&f, &guard, &original));
    assert_eq!(events_before + 1, events_after_success);
}

#[test]
fn receipt_matches_destination_for_one_and_two_asset_destinations() {
    for multi in [false, true] {
        let (f, destination, guard, draft) = setup(multi);
        let e = &f.env;
        let profile = MigrationClient::new(e, &guard).profile();
        assert_eq!(profile.destination.address, destination);
        let mut tracked = Vec::new(e);
        for asset in f.assets.iter() {
            tracked.push_back(asset);
        }
        if !tracked.contains(&f.settlement) {
            tracked.push_back(f.settlement.clone());
        }
        for route in profile.destination_assets.iter() {
            if !tracked.contains(&route.asset) {
                tracked.push_back(route.asset);
            }
        }
        let owner_before: std::vec::Vec<i128> = tracked
            .iter()
            .map(|asset| token::Client::new(e, &asset).balance(&f.owner))
            .collect();
        let guard_before: std::vec::Vec<i128> = tracked
            .iter()
            .map(|asset| token::Client::new(e, &asset).balance(&guard))
            .collect();
        let shares_before = token::Client::new(e, &destination).balance(&f.owner);
        auth(&f, &guard, &draft);
        let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
        assert_eq!(receipt.destination, destination);
        assert_eq!(receipt.owner, f.owner);
        assert_eq!(receipt.shares_spent, draft.exit.shares);
        assert_eq!(receipt.deposited.len(), draft.min_deposit.len());
        assert_eq!(receipt.converted.len(), draft.convert_inputs.len());
        assert_eq!(receipt.withdrawn.len(), draft.exit.min_withdraw.len());
        assert_eq!(receipt.swapped_out.len(), draft.exit.min_swap.len());
        assert_eq!(receipt.refund_assets, tracked);
        assert_eq!(receipt.refunds.len(), tracked.len());
        for i in 0..receipt.deposited.len() {
            assert!(receipt.deposited.get(i).unwrap() >= draft.min_deposit.get(i).unwrap());
        }
        for (i, asset) in tracked.iter().enumerate() {
            let refund = receipt.refunds.get(i as u32).unwrap();
            assert!(refund >= 0);
            assert_eq!(
                token::Client::new(e, &asset).balance(&f.owner),
                owner_before[i] + refund
            );
            assert_eq!(
                token::Client::new(e, &asset).balance(&guard),
                guard_before[i]
            );
        }
        assert!(receipt.destination_shares > 0);
        assert_eq!(
            token::Client::new(e, &destination).balance(&f.owner),
            shares_before + receipt.destination_shares
        );
    }
}

#[test]
fn destination_minimum_failure_reverts_every_ledger_entry() {
    let (f, _, guard, mut draft) = setup(true);
    draft.min_destination_shares = 100_000_000_000_000;
    auth(&f, &guard, &draft);
    let before = f.env.to_snapshot().ledger;
    assert_eq!(
        MigrationClient::new(&f.env, &guard).try_execute_migration(&draft),
        Err(Ok(soroban_sdk::Error::from_contract_error(1012)))
    );
    assert_eq!(before, f.env.to_snapshot().ledger);
    draft.min_destination_shares = 1;
    auth(&f, &guard, &draft);
    MigrationClient::new(&f.env, &guard).execute_migration(&draft);
}

#[test]
fn settlement_deposit_is_counted_once_in_receipt_totals() {
    let (f, destination, guard, draft) = setup(false);
    let e = &f.env;
    assert_eq!(draft.convert_inputs, vec![e, 0]);
    let owner_before = token::Client::new(e, &f.settlement).balance(&f.owner);
    let guard_before = token::Client::new(e, &f.settlement).balance(&guard);
    let destination_before = token::Client::new(e, &f.settlement).balance(&destination);
    let shares_before = token::Client::new(e, &destination).balance(&f.owner);
    auth(&f, &guard, &draft);
    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
    assert_eq!(receipt.destination, destination);
    assert_eq!(receipt.deposited.len(), 1);
    assert_eq!(receipt.converted, vec![e, 0]);
    assert_eq!(
        receipt
            .refund_assets
            .iter()
            .filter(|asset| *asset == f.settlement)
            .count(),
        1
    );
    let index = receipt.refund_assets.first_index_of(&f.settlement).unwrap();
    let refund = receipt.refunds.get(index).unwrap();
    let deposited = receipt.deposited.get(0).unwrap();
    assert_eq!(deposited + refund, receipt.received);
    assert_eq!(deposited, receipt.received);
    assert_eq!(refund, 0);
    assert_eq!(
        token::Client::new(e, &f.settlement).balance(&f.owner),
        owner_before + refund
    );
    assert_eq!(
        token::Client::new(e, &f.settlement).balance(&guard),
        guard_before
    );
    assert_eq!(
        token::Client::new(e, &f.settlement).balance(&destination),
        destination_before + deposited
    );
    assert_eq!(
        token::Client::new(e, &destination).balance(&f.owner),
        shares_before + receipt.destination_shares
    );
}

#[test]
fn migration_deadlines_are_exclusive_and_rejection_preserves_full_state() {
    for multi in [false, true] {
        for expire_time in [false, true] {
            let (f, _, guard, draft) = setup(multi);
            auth(&f, &guard, &draft);
            f.env.ledger().with_mut(|ledger| {
                if expire_time {
                    ledger.timestamp = draft.exit.valid_before_time;
                } else {
                    ledger.sequence_number = draft.exit.valid_before_ledger;
                }
            });
            let before = f.env.to_snapshot().ledger;
            assert_eq!(
                MigrationClient::new(&f.env, &guard).try_execute_migration(&draft),
                Err(Ok(soroban_sdk::Error::from_contract_error(1003)))
            );
            assert_eq!(before, f.env.to_snapshot().ledger);
        }
    }
}

#[test]
fn migration_succeeds_at_the_last_valid_time_and_ledger() {
    for multi in [false, true] {
        let (f, destination, guard, draft) = setup(multi);
        auth(&f, &guard, &draft);
        f.env.ledger().with_mut(|ledger| {
            ledger.timestamp = draft.exit.valid_before_time - 1;
            ledger.sequence_number = draft.exit.valid_before_ledger - 1;
        });
        let source_before = token::Client::new(&f.env, &f.vault).balance(&f.owner);
        let destination_before = token::Client::new(&f.env, &destination).balance(&f.owner);
        let receipt = MigrationClient::new(&f.env, &guard).execute_migration(&draft);
        assert_eq!(receipt.timestamp, draft.exit.valid_before_time - 1);
        assert_eq!(receipt.ledger, draft.exit.valid_before_ledger - 1);
        assert_eq!(
            token::Client::new(&f.env, &f.vault).balance(&f.owner),
            source_before - draft.exit.shares
        );
        assert_eq!(
            token::Client::new(&f.env, &destination).balance(&f.owner),
            destination_before + receipt.destination_shares
        );
    }
}
#[test]
fn large_destination_reserves_keep_exact_integer_amounts() {
    // One past the largest integer a host Number represents exactly.
    let reserve: i128 = 9_007_199_254_740_993;
    assert!(reserve > (1i128 << 53));
    let (f, destination, guard, draft) = setup_with_destination_reserve(true, reserve);
    let e = &f.env;
    let profile = MigrationClient::new(e, &guard).profile();
    let assets: std::vec::Vec<Address> = profile
        .destination_assets
        .iter()
        .map(|route| route.asset)
        .collect();
    assert_eq!(assets.len(), 2);
    let reserve_before: std::vec::Vec<i128> = assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&destination))
        .collect();
    assert_eq!(reserve_before, std::vec![reserve, reserve]);
    let owner_before: std::vec::Vec<i128> = assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&f.owner))
        .collect();
    let guard_before: std::vec::Vec<i128> = assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&guard))
        .collect();
    let shares_before = token::Client::new(e, &destination).balance(&f.owner);
    auth(&f, &guard, &draft);
    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
    let limiting = core::cmp::min(
        receipt.converted.get(0).unwrap(),
        receipt.converted.get(1).unwrap(),
    );
    assert!(limiting > 0);
    assert_eq!(receipt.deposited, vec![e, limiting, limiting]);
    for (i, asset) in assets.iter().enumerate() {
        let deposited = receipt.deposited.get(i as u32).unwrap();
        assert_eq!(
            token::Client::new(e, asset).balance(&destination),
            reserve_before[i] + deposited
        );
        let index = receipt.refund_assets.first_index_of(asset).unwrap();
        let refund = receipt.refunds.get(index).unwrap();
        assert_eq!(
            token::Client::new(e, asset).balance(&f.owner),
            owner_before[i] + refund
        );
        assert_eq!(
            token::Client::new(e, asset).balance(&guard),
            guard_before[i]
        );
    }
    assert!(receipt.destination_shares > 0);
    assert_eq!(
        token::Client::new(e, &destination).balance(&f.owner),
        shares_before + receipt.destination_shares
    );
}

#[test]
fn missing_auth_expiry_and_overspending_are_rejected() {
    let (f, _, guard, draft) = setup(true);
    let before = f.env.to_snapshot().ledger;
    assert!(MigrationClient::new(&f.env, &guard)
        .try_execute_migration(&draft)
        .is_err());
    assert_eq!(before, f.env.to_snapshot().ledger);
    let mut invalid = draft.clone();
    invalid.exit.valid_before_time = 1000;
    auth(&f, &guard, &invalid);
    let before = f.env.to_snapshot().ledger;
    assert!(MigrationClient::new(&f.env, &guard)
        .try_execute_migration(&invalid)
        .is_err());
    assert_eq!(before, f.env.to_snapshot().ledger);
    invalid = draft.clone();
    invalid.convert_inputs = vec![&f.env, i128::MAX, 0];
    auth(&f, &guard, &invalid);
    let before = f.env.to_snapshot().ledger;
    assert!(MigrationClient::new(&f.env, &guard)
        .try_execute_migration(&invalid)
        .is_err());
    assert_eq!(before, f.env.to_snapshot().ledger);
}

#[test]
fn replaying_a_finished_migration_keeps_the_first_receipt_and_balances() {
    // One fresh fixture, and the same valid intent used twice.
    let (f, destination, guard, draft) = setup(true);
    let e = &f.env;
    let balances_now = || {
        [
            token::Client::new(e, &f.vault).balance(&f.owner),
            token::Client::new(e, &destination).balance(&f.owner),
            token::Client::new(e, &f.settlement).balance(&f.owner),
            token::Client::new(e, &f.vault).balance(&guard),
            token::Client::new(e, &destination).balance(&guard),
            token::Client::new(e, &f.settlement).balance(&guard),
            token::Client::new(e, &f.settlement).balance(&destination),
        ]
    };

    // Baseline first, so the first call has something clear to move from.
    let baseline_balances = balances_now();
    use soroban_sdk::testutils::Events as _;
    assert!(e
        .events()
        .all()
        .filter_by_contract(&guard)
        .events()
        .is_empty());
    auth(&f, &guard, &draft);
    let first_receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
    assert_eq!(first_receipt.destination, destination);
    assert_eq!(first_receipt.owner, f.owner);
    assert_eq!(first_receipt.intent_id, draft.exit.intent_id);
    assert_eq!(first_receipt.shares_spent, draft.exit.shares);
    assert!(first_receipt.destination_shares > 0);
    assert_eq!(first_receipt.ledger, e.ledger().sequence());
    assert_eq!(first_receipt.timestamp, e.ledger().timestamp());
    assert_eq!(
        e.events().all().filter_by_contract(&guard),
        vec![
            e,
            (
                guard.clone(),
                vec![e, soroban_sdk::Symbol::new(e, "migrate_v1").into_val(e)],
                first_receipt.clone().into_val(e),
            ),
        ]
    );

    // Keep the committed result separate from the replay attempt below.
    let committed_balances = balances_now();
    assert_eq!(
        committed_balances[0],
        baseline_balances[0] - draft.exit.shares
    );
    assert_eq!(
        committed_balances[1],
        baseline_balances[1] + first_receipt.destination_shares
    );

    // The replay gets fresh auth for the same intent. It should still be
    // refused as already executed, with no second receipt and no movement.
    auth(&f, &guard, &draft);
    let ledger_before_replay = e.to_snapshot().ledger;
    assert_eq!(
        MigrationClient::new(e, &guard).try_execute_migration(&draft),
        Err(Ok(soroban_sdk::Error::from_contract_error(1008)))
    );
    assert!(e
        .events()
        .all()
        .filter_by_contract(&guard)
        .events()
        .is_empty());
    assert_eq!(balances_now(), committed_balances);
    assert_eq!(e.to_snapshot().ledger, ledger_before_replay);
}

#[test]
fn changed_destination_code_or_strategy_rejects_before_spending() {
    for strategy in [false, true] {
        let (f, destination, guard, draft) = setup(true);
        if strategy {
            let mut first = vault::Client::new(&f.env, &destination)
                .get_assets()
                .get(0)
                .unwrap();
            first.strategies = vec![
                &f.env,
                vault::Strategy {
                    address: Address::generate(&f.env),
                    name: String::from_str(&f.env, "Unsupported strategy"),
                    paused: false,
                },
            ];
            f.env.as_contract(&destination, || {
                f.env
                    .storage()
                    .instance()
                    .set(&VaultFixtureKey::AssetStrategySet(0), &first)
            });
        } else {
            let hash = f.env.deployer().upload_contract_wasm(router::WASM);
            f.env.as_contract(&destination, || {
                f.env.deployer().update_current_contract_wasm(hash)
            });
        }
        auth(&f, &guard, &draft);
        let before = f.env.to_snapshot().ledger;
        assert_eq!(
            MigrationClient::new(&f.env, &guard).try_execute_migration(&draft),
            Err(Ok(soroban_sdk::Error::from_contract_error(1007)))
        );
        assert_eq!(before, f.env.to_snapshot().ledger);
    }
}

#[test]
fn malformed_deposit_vectors_and_wrong_recipient_roll_back() {
    let (f, _, guard, draft) = setup(true);
    for case in 0..3 {
        let mut bad = draft.clone();
        match case {
            0 => bad.min_deposit = vec![&f.env, 1],
            1 => bad.min_deposit = vec![&f.env, 0, 1],
            _ => bad.exit.recipient = Address::generate(&f.env),
        }
        auth(&f, &guard, &bad);
        let before = f.env.to_snapshot().ledger;
        assert!(MigrationClient::new(&f.env, &guard)
            .try_execute_migration(&bad)
            .is_err());
        assert_eq!(before, f.env.to_snapshot().ledger);
    }
}

fn hex32(value: &BytesN<32>) -> std::string::String {
    value
        .to_array()
        .iter()
        .map(|b| std::format!("{b:02x}"))
        .collect()
}
fn json_escape(value: &str) -> std::string::String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[test]
fn host_two_fresh_partial_migration_resource_benchmark() {
    let (f, destination, guard, draft) = setup(true);
    let e = &f.env;
    let tracked = tracked_tokens(&f, &destination);
    let profile = MigrationClient::new(e, &guard).profile();
    let deposit_assets: std::vec::Vec<Address> = profile
        .destination_assets
        .iter()
        .map(|route| route.asset)
        .collect();
    let baseline = fixture_state(&f, &destination, &guard);
    let mut moves = std::vec::Vec::new();

    for move_index in 0..2u8 {
        let before_move = fixture_state(&f, &destination, &guard);
        let destination_before: std::vec::Vec<i128> = deposit_assets
            .iter()
            .map(|asset| token::Client::new(e, asset).balance(&destination))
            .collect();
        let mut intent = draft.clone();
        intent.exit.intent_id = BytesN::from_array(e, &[7 + move_index; 32]);
        auth(&f, &guard, &intent);

        // Exclude fixture setup, auth setup, balance reads and assertions from this sample.
        e.cost_estimate().budget().reset_unlimited();
        let receipt = MigrationClient::new(e, &guard).execute_migration(&intent);
        let invocation_resources = std::format!("{:?}", e.cost_estimate().resources());
        assert!(invocation_resources.starts_with("InvocationResources"));

        assert_eq!(receipt.intent_id, intent.exit.intent_id);
        assert_eq!(receipt.owner, f.owner);
        assert_eq!(receipt.destination, destination);
        assert_eq!(receipt.shares_spent, intent.exit.shares);
        assert!(receipt.destination_shares > 0);
        assert_eq!(receipt.withdrawn.len(), intent.exit.min_withdraw.len());
        assert_eq!(receipt.swapped_out.len(), intent.exit.min_swap.len());
        assert_eq!(receipt.converted.len(), intent.convert_inputs.len());
        assert_eq!(receipt.deposited.len(), deposit_assets.len() as u32);
        let mut expected_refund_assets = std::vec![f.settlement.clone()];
        for asset in f.assets.iter() {
            if !expected_refund_assets.contains(&asset) {
                expected_refund_assets.push(asset);
            }
        }
        for asset in deposit_assets.iter() {
            if !expected_refund_assets.contains(asset) {
                expected_refund_assets.push(asset.clone());
            }
        }
        assert_eq!(
            receipt.refund_assets.len(),
            expected_refund_assets.len() as u32
        );

        let after_move = fixture_state(&f, &destination, &guard);
        assert_eq!(
            after_move.source_shares,
            before_move.source_shares - intent.exit.shares
        );
        assert_eq!(
            after_move.destination_shares,
            before_move.destination_shares + receipt.destination_shares
        );
        assert_eq!(after_move.guard_assets, before_move.guard_assets);
        for (i, asset) in receipt.refund_assets.iter().enumerate() {
            let tracked_index = tracked.iter().position(|token| *token == asset).unwrap();
            let refund = receipt.refunds.get(i as u32).unwrap();
            assert!(refund >= 0);
            assert_eq!(
                after_move.owner_assets[tracked_index],
                before_move.owner_assets[tracked_index] + refund
            );
            assert_eq!(
                after_move.guard_assets[tracked_index],
                before_move.guard_assets[tracked_index]
            );
        }
        for (i, asset) in deposit_assets.iter().enumerate() {
            let deposited = receipt.deposited.get(i as u32).unwrap();
            assert!(deposited > 0);
            assert_eq!(
                token::Client::new(e, asset).balance(&destination),
                destination_before[i] + deposited
            );
        }

        moves.push(std::format!(
            "    {{\n      \"move\": {},\n      \"intent_id\": \"{}\",\n      \"committed_receipt\": {{\n        \"shares_spent\": {},\n        \"received\": {},\n        \"destination_shares\": {},\n        \"withdrawn_debug\": \"{}\",\n        \"swapped_out_debug\": \"{}\",\n        \"deposited_debug\": \"{}\",\n        \"converted_debug\": \"{}\",\n        \"refunds_debug\": \"{}\"\n      }},\n      \"invocation_resources_debug\": \"{}\"\n    }}",
            move_index as u32 + 1,
            hex32(&intent.exit.intent_id),
            receipt.shares_spent,
            receipt.received,
            receipt.destination_shares,
            json_escape(&std::format!("{:?}", receipt.withdrawn)),
            json_escape(&std::format!("{:?}", receipt.swapped_out)),
            json_escape(&std::format!("{:?}", receipt.deposited)),
            json_escape(&std::format!("{:?}", receipt.converted)),
            json_escape(&std::format!("{:?}", receipt.refunds)),
            json_escape(&invocation_resources),
        ));
    }

    let after_two_successes = fixture_state(&f, &destination, &guard);
    assert!(after_two_successes.source_shares > 0);

    // Keep the rejected move and its rollback evidence separate from both samples.
    let mut rejected = draft.clone();
    rejected.exit.intent_id = BytesN::from_array(e, &[9; 32]);
    rejected.min_destination_shares = 100_000_000_000_000;
    auth(&f, &guard, &rejected);
    let before_rejection = fixture_state(&f, &destination, &guard);
    let ledger_before_rejection = e.to_snapshot().ledger;
    let events_before_rejection = migration_event_count(&f, &guard);
    assert_eq!(before_rejection, after_two_successes);
    assert_eq!(
        MigrationClient::new(e, &guard).try_execute_migration(&rejected),
        Err(Ok(soroban_sdk::Error::from_contract_error(1012)))
    );
    assert_eq!(ledger_before_rejection, e.to_snapshot().ledger);
    assert_eq!(before_rejection, fixture_state(&f, &destination, &guard));
    assert!(!intent_reserved(&f, &guard, &rejected));
    assert_eq!(events_before_rejection, migration_event_count(&f, &guard));

    let output = std::format!(
        "{{\n  \"kind\": \"host-only migration benchmark; not a signed ledger transaction or evidence about the currently deployed executable\",\n  \"measurement_method\": \"one fresh deterministic fixture; reset the host budget immediately before each execute_migration call and capture invocation resources immediately after, so setup, baseline reads and assertions are outside both samples\",\n  \"baseline\": {{\n    \"source_shares\": {},\n    \"destination_shares\": {},\n    \"owner_assets_debug\": \"{}\",\n    \"guard_assets_debug\": \"{}\"\n  }},\n  \"moves\": [\n{}\n  ],\n  \"rejected\": {{\n    \"error_code\": 1012,\n    \"intent_id\": \"{}\",\n    \"rollback_preserved\": true,\n    \"baseline_source_shares\": {}\n  }}\n}}\n",
        baseline.source_shares,
        baseline.destination_shares,
        json_escape(&std::format!("{:?}", baseline.owner_assets)),
        json_escape(&std::format!("{:?}", baseline.guard_assets)),
        moves.join(",\n"),
        hex32(&rejected.exit.intent_id),
        before_rejection.source_shares,
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    std::fs::create_dir_all(root.join(".tooling")).unwrap();
    std::fs::write(root.join(".tooling/host-migration-benchmark.json"), output).unwrap();
}

#[test]
fn second_destination_asset_limits_deposit_and_refunds_the_rest() {
    let (f, destination, guard, mut draft) = setup(true);
    let e = &f.env;
    draft.convert_inputs = vec![e, 400_000_000, 100_000_000];
    let profile = MigrationClient::new(e, &guard).profile();
    let assets: std::vec::Vec<Address> = profile
        .destination_assets
        .iter()
        .map(|route| route.asset)
        .collect();
    assert_eq!(assets.len(), 2);
    let tracked = std::vec![assets[0].clone(), assets[1].clone(), f.settlement.clone()];
    let owner_before: std::vec::Vec<i128> = tracked
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&f.owner))
        .collect();
    let guard_before: std::vec::Vec<i128> = tracked
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&guard))
        .collect();
    let destination_before: std::vec::Vec<i128> = assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&destination))
        .collect();
    let shares_before = token::Client::new(e, &destination).balance(&f.owner);
    auth(&f, &guard, &draft);
    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
    let first_converted = receipt.converted.get(0).unwrap();
    let second_converted = receipt.converted.get(1).unwrap();
    assert!(second_converted > 0 && second_converted < first_converted);
    assert_eq!(
        receipt.deposited,
        vec![e, second_converted, second_converted]
    );
    let refund_of = |asset: &Address| {
        let index = receipt.refund_assets.first_index_of(asset).unwrap();
        receipt.refunds.get(index).unwrap()
    };
    assert_eq!(refund_of(&assets[0]), first_converted - second_converted);
    assert_eq!(refund_of(&assets[1]), 0);
    assert_eq!(refund_of(&f.settlement), receipt.received - 500_000_000);
    for (i, asset) in tracked.iter().enumerate() {
        assert_eq!(
            token::Client::new(e, asset).balance(&f.owner),
            owner_before[i] + refund_of(asset)
        );
        assert_eq!(
            token::Client::new(e, asset).balance(&guard),
            guard_before[i]
        );
    }
    for (i, asset) in assets.iter().enumerate() {
        assert_eq!(
            token::Client::new(e, asset).balance(&destination),
            destination_before[i] + receipt.deposited.get(i as u32).unwrap()
        );
    }
    assert!(receipt.destination_shares > 0);
    assert_eq!(
        token::Client::new(e, &destination).balance(&f.owner),
        shares_before + receipt.destination_shares
    );
}

#[test]
fn fresh_intent_after_idle_ledgers_executes_within_new_bounds() {
    let (f, destination, guard, original) = setup(true);
    let e = &f.env;
    let profile_before = MigrationClient::new(e, &guard).profile();
    let profile_hash_before = MigrationClient::new(e, &guard).profile_hash();

    // Advance the controlled host well past the old 64-ledger/300-second deadline window.
    e.ledger().with_mut(|ledger| {
        ledger.sequence_number = ledger.sequence_number.checked_add(1_000).unwrap();
        ledger.timestamp = ledger.timestamp.checked_add(5_000).unwrap();
    });
    let now = e.ledger().timestamp();
    let ledger_now = e.ledger().sequence();
    assert_eq!(MigrationClient::new(e, &guard).profile(), profile_before);
    assert_eq!(
        MigrationClient::new(e, &guard).profile_hash(),
        profile_hash_before
    );
    MigrationClient::new(e, &guard).extend_life();
    assert_eq!(MigrationClient::new(e, &guard).profile(), profile_before);
    assert_eq!(
        MigrationClient::new(e, &guard).profile_hash(),
        profile_hash_before
    );

    let profile = MigrationClient::new(e, &guard).profile();
    let deposit_assets: std::vec::Vec<Address> = profile
        .destination_assets
        .iter()
        .map(|route| route.asset)
        .collect();
    let tracked = tracked_tokens(&f, &destination);
    let baseline = fixture_state(&f, &destination, &guard);
    let destination_assets_before: std::vec::Vec<i128> = deposit_assets
        .iter()
        .map(|asset| token::Client::new(e, asset).balance(&destination))
        .collect();

    let mut fresh = original.clone();
    fresh.exit.intent_id = BytesN::from_array(e, &[0x63; 32]);
    fresh.exit.valid_before_time = now + 300;
    fresh.exit.valid_before_ledger = ledger_now + 64;
    assert!(now < fresh.exit.valid_before_time);
    assert!(ledger_now < fresh.exit.valid_before_ledger);
    auth(&f, &guard, &fresh);

    let receipt = MigrationClient::new(e, &guard).execute_migration(&fresh);
    assert_eq!(migration_event_count(&f, &guard), 1);
    let committed = fixture_state(&f, &destination, &guard);

    // The committed receipt and balances are measured separately from the post-idle baseline.
    assert_eq!(receipt.intent_id, fresh.exit.intent_id);
    assert_eq!(receipt.timestamp, now);
    assert_eq!(receipt.ledger, ledger_now);
    assert!(receipt.timestamp < fresh.exit.valid_before_time);
    assert!(receipt.ledger < fresh.exit.valid_before_ledger);
    assert_eq!(receipt.shares_spent, fresh.exit.shares);
    assert!(receipt.destination_shares > 0);
    assert_eq!(
        committed.source_shares,
        baseline.source_shares - fresh.exit.shares
    );
    assert_eq!(
        committed.destination_shares,
        baseline.destination_shares + receipt.destination_shares
    );
    assert_eq!(committed.guard_assets, baseline.guard_assets);
    for (i, asset) in receipt.refund_assets.iter().enumerate() {
        let tracked_index = tracked.iter().position(|token| *token == asset).unwrap();
        let refund = receipt.refunds.get(i as u32).unwrap();
        assert!(refund >= 0);
        assert_eq!(
            committed.owner_assets[tracked_index],
            baseline.owner_assets[tracked_index] + refund
        );
        assert_eq!(
            committed.guard_assets[tracked_index],
            baseline.guard_assets[tracked_index]
        );
    }
    for (i, asset) in deposit_assets.iter().enumerate() {
        let deposited = receipt.deposited.get(i as u32).unwrap();
        assert_eq!(
            token::Client::new(e, asset).balance(&destination),
            destination_assets_before[i] + deposited
        );
    }

    // Keep failure and rollback evidence for the old expired intent separate from the committed move.
    auth(&f, &guard, &original);
    let before_rejection = fixture_state(&f, &destination, &guard);
    let ledger_before_rejection = e.to_snapshot().ledger;
    assert_eq!(before_rejection, committed);
    assert_eq!(
        MigrationClient::new(e, &guard).try_execute_migration(&original),
        Err(Ok(soroban_sdk::Error::from_contract_error(1003)))
    );
    assert_eq!(migration_event_count(&f, &guard), 0);
    assert_eq!(fixture_state(&f, &destination, &guard), committed);
    assert_eq!(e.to_snapshot().ledger, ledger_before_rejection);
    assert!(!intent_reserved(&f, &guard, &original));
}

// Receipt token order, as the guard builds it: source assets in vault order, then
// the settlement asset if it is not already a source asset, then any destination
// asset the earlier passes did not already track. An asset that is both withdrawn
// and deposited appears once, at its source position.
fn expected_refund_assets(f: &Fixture, guard: &Address) -> std::vec::Vec<Address> {
    let e = &f.env;
    let mp = MigrationClient::new(e, guard).profile();
    let mut tokens: std::vec::Vec<Address> = std::vec::Vec::new();
    for r in mp.source.assets.iter() {
        tokens.push(r.asset);
    }
    if !tokens.contains(&mp.source.settlement) {
        tokens.push(mp.source.settlement.clone());
    }
    for a in mp.destination_assets.iter() {
        if !tokens.contains(&a.asset) {
            tokens.push(a.asset.clone());
        }
    }
    tokens
}

#[test]
fn refund_indexes_cover_routes_that_return_no_refund() {
    let (f, _destination, guard, draft) = setup(true);
    let e = &f.env;
    let expected = expected_refund_assets(&f, &guard);
    let owner_before: std::vec::Vec<i128> = expected
        .iter()
        .map(|a| token::Client::new(e, a).balance(&f.owner))
        .collect();

    auth(&f, &guard, &draft);
    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);

    // One positional entry per tracked asset, including assets whose route
    // refunded nothing: no entry is dropped and no index shifts.
    assert_eq!(
        receipt.refund_assets.len(),
        receipt.refunds.len(),
        "refund_assets and refunds disagree"
    );
    assert_eq!(receipt.refund_assets, Vec::from_slice(e, &expected));

    let mut zero = 0u32;
    let mut positive = 0u32;
    for (i, asset) in receipt.refund_assets.iter().enumerate() {
        let refund = receipt.refunds.get(i as u32).expect("missing refund index");
        let after = token::Client::new(e, &asset).balance(&f.owner);
        assert_eq!(
            after - owner_before[i],
            refund,
            "owner refund does not match index {i}"
        );
        assert_eq!(
            token::Client::new(e, &asset).balance(&guard),
            0,
            "index {i} left a residual balance at the guard"
        );
        if refund == 0 {
            zero += 1;
        } else {
            positive += 1;
        }
    }
    assert!(
        zero >= 2,
        "expected valid routes that refund nothing to keep an index, saw {zero}"
    );
    assert!(
        positive >= 1,
        "expected the settlement route to refund the unspent balance, saw {positive}"
    );
    assert_eq!(
        receipt.refund_assets.get(0),
        Some(f.assets.get(0).unwrap()),
        "the first refund index is the first source asset"
    );
}

/// #55: a route that commits no refund for an asset is a success with a full
/// refund index vector, which is a different state from a rejected migration.
/// The rejected case has no receipt at all, so a client must not read "no
/// refund" out of the absence of receipt evidence.
#[test]
fn a_zero_refund_route_is_not_the_same_state_as_a_rejected_migration() {
    let (f, _destination, guard, draft) = setup(true);
    auth(&f, &guard, &draft);
    assert_eq!(migration_event_count(&f, &guard), 0);
    let receipt = MigrationClient::new(&f.env, &guard).execute_migration(&draft);
    assert_eq!(migration_event_count(&f, &guard), 1);
    assert!(
        receipt.refunds.iter().any(|r| r == 0),
        "expected a zero refund"
    );
    assert_eq!(receipt.refunds.len(), receipt.refund_assets.len());

    // Same route, one ledger past the deadline: the call is rejected before any
    // balance moves and no receipt is emitted, so nothing is reported as refunded.
    let (f, _destination, guard, draft) = setup(true);
    auth(&f, &guard, &draft);
    f.env.ledger().with_mut(|ledger| {
        ledger.timestamp = draft.exit.valid_before_time;
    });
    assert_eq!(
        MigrationClient::new(&f.env, &guard).try_execute_migration(&draft),
        Err(Ok(soroban_sdk::Error::from_contract_error(1003)))
    );
    assert_eq!(migration_event_count(&f, &guard), 0);
}

#[test]
fn refund_receipt_order_is_stable_when_source_and_destination_assets_overlap() {
    for multi in [false, true] {
        let (f, _destination, guard, draft) = setup(multi);
        let e = &f.env;
        let expected = expected_refund_assets(&f, &guard);
        auth(&f, &guard, &draft);
        let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);
        let mp = MigrationClient::new(e, &guard).profile();

        // Overlap is collapsed: an asset withdrawn from the source and deposited
        // into the destination is listed once, at its source position.
        assert_eq!(receipt.refund_assets, Vec::from_slice(e, &expected));
        let mut unique: std::vec::Vec<Address> = std::vec::Vec::new();
        for asset in receipt.refund_assets.iter() {
            assert!(
                !unique.contains(&asset),
                "refund_assets lists an asset twice: {asset:?}"
            );
            unique.push(asset);
        }
        assert_eq!(unique.len(), expected.len());

        let mut source_count = 0u32;
        for r in mp.source.assets.iter() {
            assert_eq!(
                receipt.refund_assets.first_index_of(&r.asset),
                Some(source_count),
                "source asset {source_count} is not at its source index"
            );
            source_count += 1;
        }
        // A destination asset the source never held is appended after the source
        // block (the settlement asset may occupy the slot right after it), so the
        // destination routes never shift a source refund index.
        let mut appended = 0u32;
        for a in mp.destination_assets.iter() {
            let index = receipt
                .refund_assets
                .first_index_of(&a.asset)
                .expect("destination asset missing from refund_assets");
            let mut is_source = false;
            for r in mp.source.assets.iter() {
                if r.asset == a.asset {
                    is_source = true;
                }
            }
            if !is_source && a.asset != mp.source.settlement {
                assert!(
                    index >= source_count,
                    "destination only asset sits inside the source block"
                );
                appended += 1;
            }
        }
        assert_eq!(
            receipt.refunds.len(),
            receipt.refund_assets.len(),
            "refund indexes drift from the asset order"
        );
        if multi {
            assert_eq!(appended, 1, "expected one destination only asset");
            assert_eq!(receipt.refund_assets.len(), source_count + 2);
        } else {
            assert_eq!(receipt.refund_assets.len(), source_count + 1);
            assert_eq!(
                receipt.refund_assets.get(source_count),
                Some(mp.source.settlement.clone()),
                "the settlement asset follows the source block"
            );
        }
    }
}

#[test]
fn successful_migration_emits_one_guard_event_with_the_committed_receipt() {
    let (f, destination, guard, draft) = setup(true);
    let e = &f.env;

    assert_eq!(migration_event_count(&f, &guard), 0);
    assert_eq!(migration_event_count(&f, &f.vault), 0);
    assert_eq!(migration_event_count(&f, &destination), 0);

    auth(&f, &guard, &draft);
    let receipt = MigrationClient::new(e, &guard).execute_migration(&draft);

    // The migration event belongs to the trusted migration emitter, not either vault.
    assert_eq!(migration_event_count(&f, &guard), 1);
    assert_eq!(migration_event_count(&f, &f.vault), 0);
    assert_eq!(migration_event_count(&f, &destination), 0);
    assert_eq!(
        e.events().all().filter_by_contract(&guard),
        vec![
            e,
            (
                guard.clone(),
                vec![e, Symbol::new(e, "migrate_v1").into_val(e)],
                receipt.clone().into_val(e),
            ),
        ]
    );

    // Event identifiers and accounting fields are the committed receipt values.
    assert_eq!(receipt.intent_id, draft.exit.intent_id);
    assert_eq!(receipt.owner, draft.exit.owner);
    assert_eq!(receipt.destination, destination);
    assert_eq!(receipt.shares_spent, draft.exit.shares);
    assert!(receipt.destination_shares > 0);
}
