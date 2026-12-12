use persistence::migrate;
use sqlx::PgPool;

const WINDOWS: &str = r#"{
  "asia":{"timezone":"Asia/Tokyo","start":"09:00","end":"18:00"},
  "london":{"timezone":"Europe/London","start":"08:00","end":"17:00"},
  "new_york":{"timezone":"America/New_York","start":"08:00","end":"17:00"}
}"#;

async fn classify_with_windows(
    pool: &PgPool,
    at: &str,
    windows: &str,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar("SELECT journal_classify_session($1::timestamptz, $2::jsonb)")
        .bind(at)
        .bind(windows)
        .fetch_one(pool)
        .await
}

async fn classify(pool: &PgPool, at: &str) -> Result<String, sqlx::Error> {
    classify_with_windows(pool, at, WINDOWS).await
}

#[sqlx::test]
async fn classifies_market_sessions_with_iana_dst_and_fails_closed(
    pool: PgPool,
) -> Result<(), Box<dyn std::error::Error>> {
    migrate(&pool).await?;

    assert_eq!(classify(&pool, "2026-01-12T02:00:00Z").await?, "Asia");
    assert_eq!(classify(&pool, "2026-01-12T09:00:00Z").await?, "London");

    // Changing session rules reclassifies the same historical UTC entry instant.
    const REVISED_WINDOWS: &str = r#"{
      "asia":{"timezone":"Asia/Tokyo","start":"09:00","end":"18:00"},
      "london":{"timezone":"Europe/London","start":"10:00","end":"17:00"},
      "new_york":{"timezone":"America/New_York","start":"08:00","end":"17:00"}
    }"#;
    assert_eq!(
        classify_with_windows(&pool, "2026-01-12T09:00:00Z", REVISED_WINDOWS).await?,
        "Unclassified"
    );
    assert_eq!(classify(&pool, "2026-01-12T14:00:00Z").await?, "Overlap");
    assert_eq!(classify(&pool, "2026-01-12T18:00:00Z").await?, "New York");
    assert_eq!(classify(&pool, "2026-01-12T23:00:00Z").await?, "Unclassified");
    // Session starts are inclusive and session ends are exclusive.
    assert_eq!(classify(&pool, "2026-01-12T00:00:00Z").await?, "Asia");
    // Tokyo and London briefly overlap in the default windows.
    assert_eq!(classify(&pool, "2026-01-12T08:00:00Z").await?, "Overlap");
    assert_eq!(classify(&pool, "2026-01-12T17:00:00Z").await?, "New York");
    assert_eq!(classify(&pool, "2026-01-12T22:00:00Z").await?, "Unclassified");

    // US DST has started, but UK DST has not yet started.
    assert_eq!(classify(&pool, "2026-03-23T12:30:00Z").await?, "Overlap");
    // After the UK transition, this instant is inside London but before New York opens.
    assert_eq!(classify(&pool, "2026-03-30T11:30:00Z").await?, "London");

    let missing: String =
        sqlx::query_scalar("SELECT journal_classify_session(NULL, $1::jsonb)")
            .bind(WINDOWS)
            .fetch_one(&pool)
            .await?;
    assert_eq!(missing, "Unclassified");

    let invalid_zone: String = sqlx::query_scalar(
        r#"SELECT journal_classify_session(
            '2026-01-12T12:00:00Z'::timestamptz,
            '{"asia":{"timezone":"Not/AZone","start":"09:00","end":"18:00"},
              "london":{"timezone":"Europe/London","start":"08:00","end":"17:00"},
              "new_york":{"timezone":"America/New_York","start":"08:00","end":"17:00"}}'::jsonb
        )"#
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(invalid_zone, "Unclassified");

    let invalid_window: String = sqlx::query_scalar(
        r#"SELECT journal_classify_session(
            '2026-01-12T12:00:00Z'::timestamptz,
            '{"asia":{"timezone":"Asia/Tokyo","start":"18:00","end":"09:00"},
              "london":{"timezone":"Europe/London","start":"08:00","end":"17:00"},
              "new_york":{"timezone":"America/New_York","start":"08:00","end":"17:00"}}'::jsonb
        )"#
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(invalid_window, "Unclassified");

    let malformed: String = sqlx::query_scalar(
        r#"SELECT journal_classify_session(
            '2026-01-12T12:00:00Z'::timestamptz,
            '{"asia":{"timezone":"Asia/Tokyo","start":"invalid","end":"18:00"}}'::jsonb
        )"#
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(malformed, "Unclassified");

    Ok(())
}
