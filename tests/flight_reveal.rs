use caskhead::{
    application::flights::draw_flight,
    domain::{BottleId, CollectionQuery, Rating},
    storage,
};

#[tokio::test]
async fn different_host_assignments_give_identical_participant_bytes_until_reveal() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,notes) VALUES
            (zeroblob(16),'Private rye','First recipe'),
            (unhex(printf('%032x', 1)),'Secret malt','Second recipe');
         WITH purchases(n, label) AS (VALUES (1,0),(2,0),(3,1),(4,1))
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
            SELECT unhex(printf('%032x',n)),unhex(printf('%032x',label)),700,n,'opened'
            FROM purchases;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut responses = Vec::new();
    for (search, first) in [("rye", 1_u128), ("malt", 3)] {
        let query = CollectionQuery {
            search: search.into(),
            ..Default::default()
        };
        let mut host = draw_flight(&pool, &query, 2).await.unwrap();
        let order = host.assignments().to_vec();
        let mut ids = order.clone();
        ids.sort_unstable_by_key(|id| id.0);
        assert_eq!(ids, [first, first + 1].map(|n| BottleId(n.to_be_bytes())));
        let score = Rating::from_tenths(0).unwrap();
        assert!(host.set_score(1, Some(score)));
        assert!(!host.set_score(3, Some(score)));
        let bytes = serde_json::to_string(host.blind_sheet()).unwrap();
        assert_eq!(
            bytes,
            r#"[{"slot":1,"rating_tenths":0},{"slot":2,"rating_tenths":null}]"#
        );
        responses.push(bytes);
        assert_eq!(
            host.reveal(),
            vec![(order[0], Some(score)), (order[1], None)]
        );
    }
    assert_eq!(responses[0], responses[1]);
}
