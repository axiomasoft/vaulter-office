use office_jobs::{
    DocumentMeta, ExtractionKey, ExtractionLimits, Fragment, FragmentCoordinate, SearchIndex,
    WorkerError,
};

fn meta(workspace: &str, resource: &str, root: &str, title: &str, path: &str, rev: u64) -> DocumentMeta {
    DocumentMeta {
        workspace: workspace.into(),
        resource: resource.into(),
        root: root.into(),
        title: title.into(),
        path: path.into(),
        kind: "docx".into(),
        revision: rev,
        updated_at: 1_700_000_000,
    }
}

fn key(workspace: &str, resource: &str, rev: u64) -> ExtractionKey {
    ExtractionKey {
        workspace: workspace.into(),
        resource: resource.into(),
        revision: rev,
        extractor_version: "v1".into(),
    }
}

#[test]
fn truncated_scan_does_not_delete_existing_entries() {
    let mut index = SearchIndex::new(ExtractionLimits::default());
    index
        .publish_prepared(
            meta("ws-a", "r1", "/docs", "Акт приёмки 101", "/docs/акт-101.docx", 1),
            vec![Fragment {
                text: "Акт приёмки 101 подписан".into(),
                coordinate: FragmentCoordinate::page(1),
            }],
        )
        .unwrap();

    // Aborted/truncated scan that didn't see r1
    let gen1 = index.begin_scan("ws-a", "/docs");
    let removed = index.finish_scan(gen1, false).unwrap();
    assert_eq!(removed, 0);
    assert_eq!(index.search("ws-a", "акт").len(), 1);

    // Completed scan that still didn't see r1 -> deletes r1
    let gen2 = index.begin_scan("ws-a", "/docs");
    let removed = index.finish_scan(gen2, true).unwrap();
    assert_eq!(removed, 1);
    assert!(index.search("ws-a", "акт").is_empty());
}

#[test]
fn worker_crash_marks_name_only_and_continues_queue() {
    let mut index = SearchIndex::new(ExtractionLimits::default());
    assert!(!index.limits().network_allowed);

    assert!(index.enqueue(
        key("ws-a", "bad", 1),
        meta("ws-a", "bad", "/docs", "Повреждённый отчёт.docx", "/docs/bad.docx", 1),
    ));
    assert!(index.enqueue(
        key("ws-a", "good", 1),
        meta("ws-a", "good", "/docs", "Итоговый отчёт.docx", "/docs/good.docx", 1),
    ));

    let first = index
        .process_next(|job, _limits| {
            if job.key.resource == "bad" {
                Err(WorkerError::Crashed("simulated oom".into()))
            } else {
                Ok(vec![])
            }
        })
        .unwrap();
    assert_eq!(first, Some(("bad".into(), true)));

    let second = index
        .process_next(|_job, _limits| {
            Ok(vec![Fragment {
                text: "Формула =SUM(A1:A10) итоговый расчёт".into(),
                coordinate: FragmentCoordinate::range("A1:A10"),
            }])
        })
        .unwrap();
    assert_eq!(second, Some(("good".into(), false)));

    // Name-only document is still found by title, with no snippet
    let bad_hits = index.search("ws-a", "поврежденный");
    assert_eq!(bad_hits.len(), 1);
    assert!(bad_hits[0].name_only);
    assert!(bad_hits[0].snippet.is_none());

    // Next document has full snippet and coordinate
    let good_hits = index.search("ws-a", "расчет");
    assert_eq!(good_hits.len(), 1);
    assert!(!good_hits[0].name_only);
    assert_eq!(
        good_hits[0].coordinate,
        Some(FragmentCoordinate::range("A1:A10"))
    );
}

#[test]
fn workspace_isolation_for_same_named_reports() {
    let mut index = SearchIndex::new(ExtractionLimits::default());
    index
        .publish_prepared(
            meta("ws-a", "r-shared", "/docs", "Отчёт.docx", "/docs/Отчёт.docx", 1),
            vec![Fragment {
                text: "Данные пространства Альфа".into(),
                coordinate: FragmentCoordinate::page(2),
            }],
        )
        .unwrap();
    index
        .publish_prepared(
            meta("ws-b", "r-shared", "/docs", "Отчёт.docx", "/docs/Отчёт.docx", 1),
            vec![Fragment {
                text: "Данные пространства Бета".into(),
                coordinate: FragmentCoordinate::page(5),
            }],
        )
        .unwrap();

    let hits_a = index.search("ws-a", "альфа");
    assert_eq!(hits_a.len(), 1);
    assert_eq!(hits_a[0].coordinate, Some(FragmentCoordinate::page(2)));
    assert!(index.search("ws-a", "бета").is_empty());

    let hits_b = index.search("ws-b", "бета");
    assert_eq!(hits_b.len(), 1);
    assert_eq!(hits_b[0].coordinate, Some(FragmentCoordinate::page(5)));
    assert!(index.search("ws-b", "альфа").is_empty());
}

#[test]
fn access_revocation_hides_entry_before_physical_purge() {
    let mut index = SearchIndex::new(ExtractionLimits::default());
    index
        .publish_prepared(
            meta("ws-a", "secret", "/docs", "Договор 42", "/docs/Договор 42.docx", 1),
            vec![Fragment {
                text: "Конфиденциальный пункт договора".into(),
                coordinate: FragmentCoordinate::block("p-7"),
            }],
        )
        .unwrap();

    assert_eq!(index.search("ws-a", "конфиденциальный").len(), 1);
    index.revoke_access("ws-a", "secret");
    assert!(index.search("ws-a", "конфиденциальный").is_empty());
    assert!(index.search("ws-a", "договор").is_empty());
    assert_eq!(index.pending_purges(), 1);

    assert_eq!(index.run_purge(), 1);
    assert_eq!(index.pending_purges(), 0);
}

#[test]
fn exclusions_temp_files_yo_normalization_and_rollback() {
    let mut index = SearchIndex::new(ExtractionLimits::default());
    index.add_exclusion("ws-a", "/docs/private/");

    assert!(!index.enqueue(
        key("ws-a", "priv", 1),
        meta("ws-a", "priv", "/docs", "Секрет", "/docs/private/a.docx", 1),
    ));
    assert!(!index.enqueue(
        key("ws-a", "tmp", 1),
        meta("ws-a", "tmp", "/docs", "~$temp.docx", "/docs/~$temp.docx", 1),
    ));

    index
        .publish_prepared(
            meta("ws-a", "ok", "/docs", "Отчёт о приёмке", "/docs/приёмка.docx", 1),
            vec![Fragment {
                text: "Учёт выполненных работ".into(),
                coordinate: FragmentCoordinate::page(1),
            }],
        )
        .unwrap();

    assert_eq!(index.search("ws-a", "учет").len(), 1);
    assert_eq!(index.search("ws-a", "УЧЁТ").len(), 1);

    // Rollback removes fragments but keeps name-only search
    assert_eq!(index.rollback_content_index("ws-a"), 1);
    assert!(index.search("ws-a", "учет").is_empty());
    let name_hits = index.search("ws-a", "приемке");
    assert_eq!(name_hits.len(), 1);
    assert!(name_hits[0].name_only);
}
