use std::{env, error::Error, io};

use sqlx::postgres::PgPoolOptions;

fn required(name: &str) -> Result<String, Box<dyn Error>> {
    env::var(name).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("missing required environment variable: {name}"),
        )
        .into()
    })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let database_url = required("MIGRATOR_DATABASE_URL")?;
    let email = required("EDGENEST_BOOTSTRAP_PLATFORM_ADMIN_EMAIL")?
        .trim()
        .to_ascii_lowercase();
    let confirmation = required("EDGENEST_BOOTSTRAP_PLATFORM_ADMIN_CONFIRM_EMAIL")?
        .trim()
        .to_ascii_lowercase();

    if email.is_empty() || email != confirmation {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "confirmation email must exactly match the target administrator email",
        )
        .into());
    }
    if email.len() > 254 || email.chars().any(char::is_whitespace) || !email.contains('@') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "target administrator email is invalid",
        )
        .into());
    }

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await?;
    let mut transaction = pool.begin().await?;

    let account = sqlx::query_as::<_, (String, bool)>(
        "SELECT id, is_active FROM identity_users WHERE lower(email)=lower($1) FOR UPDATE",
    )
    .bind(&email)
    .fetch_optional(&mut *transaction)
    .await?;

    let (user_id, is_active) = account.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "no EdgeNest identity account exists for the confirmed email; register and verify the account first",
        )
    })?;

    if !is_active {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the target identity account is inactive; refusing to grant platform access",
        )
        .into());
    }

    let granted_user_id: String = sqlx::query_scalar(
        r#"
        INSERT INTO platform_admin_grants (user_id, granted_by, grant_reason)
        VALUES ($1, $1, 'Initial EdgeNest platform administrator bootstrap')
        ON CONFLICT (user_id) DO UPDATE
        SET
            revoked_by = NULL,
            revoked_at = NULL,
            grant_reason = EXCLUDED.grant_reason,
            granted_at = CASE
                WHEN platform_admin_grants.revoked_at IS NOT NULL THEN NOW()
                ELSE platform_admin_grants.granted_at
            END
        RETURNING user_id
        "#,
    )
    .bind(&user_id)
    .fetch_one(&mut *transaction)
    .await?;

    transaction.commit().await?;
    pool.close().await;

    println!(
        "Platform administrator grant is active for {email} (user_id: {granted_user_id})."
    );
    println!("Sign out of EdgeNest and sign in again before opening /admin.");
    Ok(())
}
