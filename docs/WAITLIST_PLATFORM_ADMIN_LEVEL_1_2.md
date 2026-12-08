# EdgeNest Waitlist and Platform Administration — Level 1 & 2

## Scope
This change introduces persistent waitlist intake and an internal platform-admin review surface. It does not activate approval-gated workspace access; that is the separate access-control milestone. Public self-registration therefore remains unchanged until that milestone is implemented and deployed.

## API
- `POST /api/v1/waitlist`: public application intake; normalizes email and treats duplicate submissions as accepted without exposing the existing record.
- `GET /api/v1/platform-admin/waitlist?status=PENDING&limit=50&offset=0`: platform-admin-only listing.
- `POST /api/v1/platform-admin/waitlist/{id}/decision`: platform-admin-only APPROVED/REJECTED decision, pending-only and transactionally audited.

## First platform-admin bootstrap
Platform grants are deliberately independent of organization OWNER/ADMIN roles. After the migration is applied, bootstrap the first trusted staff account through a controlled database-admin session (never from a public API or client-supplied role):
```sql
INSERT INTO platform_admin_grants (user_id, granted_by, grant_reason)
SELECT id, id, 'Initial EdgeNest platform administrator bootstrap'
FROM identity_users
WHERE email = lower('REPLACE-WITH-TRUSTED-STAFF-EMAIL')
ON CONFLICT (user_id) DO UPDATE
SET revoked_at = NULL, revoked_by = NULL,
    grant_reason = EXCLUDED.grant_reason, granted_at = NOW();
```
Run only after independently verifying the target account identity. Record the operator and change in your deployment/change log.

## Operational notes
- The migration is forward-only and must be applied through the existing migration-owner deployment path.
- Configure Cloudflare/WAF rate limiting and bot protection for public waitlist submissions.
- This milestone does not send approval/rejection email; decisions are visible to staff and recorded in the database.
- The existing 90-day journal offer is marketing copy only here; this migration does not create entitlements or alter pricing.
- Approval does not yet grant workspace access. Do not represent Level 1/2 as complete access gating.
