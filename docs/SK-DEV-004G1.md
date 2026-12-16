# SK-DEV-004G1 | Registered household storage

This is a proposed database increment based on SK-API-001 OpenAPI 1.1, the existing household namespace and the 004A identity schema. The original SK-DBD-001 text was unavailable. No household routes, messaging, guest conversion, diners, allergies or planning settings are implemented here.

## Decisions for review

- The Kuwait pilot fixes KWD and Asia/Kuwait. Names can be Arabic or English. One registered account can participate in several households. Each household must commit with exactly one OWNER. New members and new owners must be verified and enabled. The membership view excludes unavailable users. A disabled owner's existing household needs explicit recovery, never automatic reassignment.
- Account-backed membership is separate from diners. Roles for registered members are OWNER, EDITOR, SHOPPER, COOK and VIEWER. GUEST is reserved for a separate guest flow. Household and membership revisions support later conditional updates. Include household and user identity in resource validators and use joined_at to distinguish a rejoined member.
- Use a transaction to insert a household and then its OWNER membership. The deferred composite foreign key enforces both household and owner identity at commit. For transfer, lock the household, check the caller and target, demote the previous owner to a selected non-owner role, promote the existing member, then change owner_user_id before commit. Open invitations are automatically revoked on transfer. The former owner's final role is a service decision.
- Store only a 32-byte invitation digest. Issuance requires the current eligible owner's ID. Revoke an outstanding invitation before reissue, including an expired row. Acceptance sets accepted_by on a pending row. The trigger checks time, recipient email and eligibility, inserts the assigned membership and stamps accepted_at in the same transaction. Existing members cannot gain privileges via re-invitation. Terminal rows cannot be reopened by UPDATE.
- These are relational constraints, not full authorization. Do not expose tables or the view to clients. The next repository must derive the caller from a validated session, filter every lookup by household and caller, and verify owner authority under lock. For invitation operations lock the household before the invitation. Use a consistent lock order and handle transaction conflicts. Verify the submitted token digest and pending status before acceptance. Never accept invited_by or accepted_by directly from client input.
- API policy for the next increments permits registered creation/listing, scoped household reads, owner-only changes and invitations, and member listing by OWNER or EDITOR. Keep idempotency, If-Match, invitation delivery, expiry policy, ownership recovery and audit behavior explicit before enabling routes.

## Local workflow

From feat/account-sessions at 707ddd7 create feat/households. The installer also accepts an unchanged tree after a merge commit retaining 707ddd7. Keep the extracted package outside Git.

```bash
python3 ~/Downloads/SK-DEV-004G1/install.py
python3 ~/Downloads/SK-DEV-004G1/install.py --apply
git status --short -uall
git --no-pager diff -- tests/ci_integration.sh
bash -n tests/ci_integration.sh
sqlx migrate info
SK_RUN_CI_INTEGRATION=1 SK_CI_IMAGE="$(docker inspect --format '{{.Image}}' sk-postgres)" bash tests/ci_integration.sh
```

Stop on an error. The installer only writes files. Expect five installed migrations and one pending locally. Run the integration suite on its disposable PostgreSQL 18 instance before backing up and migrating development. The suite tests both down scripts in dependency order inside a transaction and restores the fixtures by rollback. Never run the down scripts on the primary database. The household down script refuses populated storage.
