# EdgeNest Waitlist and Platform Administration — Level 1 & 2

## Scope
This change introduces persistent waitlist intake and an internal platform-admin review surface. It does not activate approval-gated workspace access; that is the separate access-control milestone. Public self-registration therefore remains unchanged until that milestone is implemented and deployed.

## API
- `POST /api/v1/waitlist`: public application intake; normalizes email and treats duplicate submissions as accepted without exposing the existing record.
- `GET /api/v1/platform-admin/waitlist?status=PENDING&limit=50&offset=0`: platform-admin-only listing.
- `POST /api/v1/platform-admin/waitlist/{id}/decision`: platform-admin-only APPROVED/REJECTED decision, pending-only and transactionally audited.

## First platform-admin bootstrap

Platform grants are deliberately independent of organization OWNER/ADMIN roles. The first trusted staff account must be granted access through the one-shot `bootstrap-platform-admin` operator binary. It uses the migration-owner database credential, verifies that the account exists and is active, requires an explicit matching email confirmation, and writes the grant transactionally. It is not an HTTP endpoint and must never be exposed to public clients.

Run from a trusted operator environment with access to the production identity database:

```bash
export MIGRATOR_DATABASE_URL='(migration-owner PostgreSQL connection string)'
export EDGENEST_BOOTSTRAP_PLATFORM_ADMIN_EMAIL='(trusted staff login email)'
export EDGENEST_BOOTSTRAP_PLATFORM_ADMIN_CONFIRM_EMAIL='(same trusted staff login email)'

cargo run --release -p identity-api --bin bootstrap-platform-admin
```

The command is safe to retry: it does not reset the grant timestamp for an already-active grant. It refuses to proceed if the email confirmation differs, the account does not exist, or the account is inactive. The grant records the initial administrator as both the target and grantor because no prior platform administrator exists during first bootstrap.

Unset the environment variables after the one-time operation. Do not add these values to Render service environment variables, GitHub Actions secrets, source control, or a deployment manifest. Record the operator and change in your deployment/change log. After the command succeeds, sign out and sign back into EdgeNest so the browser obtains a fresh session before opening `/admin`.

## Operational notes
- The migration is forward-only and must be applied through the existing migration-owner deployment path.
- Configure Cloudflare/WAF rate limiting and bot protection for public waitlist submissions.
- This milestone does not send approval/rejection email; decisions are visible to staff and recorded in the database.
- The existing 90-day journal offer is marketing copy only here; this migration does not create entitlements or alter pricing.
- Approval does not yet grant workspace access. Do not represent Level 1/2 as complete access gating.
