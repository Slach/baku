//! Each operation reopens the store: delivery and cache identity must
//! survive the agent that performed the preceding operation.
use ba_supervisor::tasks::{Producer, Store};
use serde_json::json;
use std::fs;
use tear_pbt::prelude::*;

#[tear_pbt::test(profile = "pr")]
fn task_recipe() {
    property(r#gen::tuple((r#gen::u32_range(1..=10000), r#gen::bytes_len(24))), |_, (driver, data)| {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let store = || Store::new(root);
        let wait = || store().wait(&json!({"as":"ink","timeout_ms":0}), &mut || {}).unwrap();
        let card = store().task(&json!({"as":"lead","op":"add","title":"paint","to":"ink"})).unwrap();
        prop_assert_eq!(wait()["tasks"][0]["id"], card["id"]);
        prop_assert_eq!(wait()["timed_out"], true);
        let asset = root.join("plate");
        fs::write(&asset, &data).unwrap();
        let publish = || store().put(&json!({"as":"ink","name":"source","path":asset}), None).unwrap();
        publish();
        let actor = |gpu| Producer::capture(&json!("scene"), &json!(gpu), 1, vec![]).unwrap();
        let query = |name: &str| json!({"as":"ink","name":"print","from":["source"],"path":root.join(name),"recipe":"preview"});
        let mut record = query("first.png");
        let miss = store().put(&record, Some(&actor(0))).unwrap();
        prop_assert_eq!(miss["hit"], false);
        fs::write(root.join("first.png"), &data).unwrap();
        record["record"] = miss["record"].clone();
        store().put(&record, Some(&actor(driver))).unwrap();
        prop_assert_eq!(store().put(&query("other.png"), Some(&actor(driver + 1))).unwrap()["hit"], false);
        prop_assert!(!root.join("other.png").exists());
        prop_assert_eq!(store().put(&query("hit.png"), Some(&actor(driver))).unwrap()["hit"], true);
        prop_assert_eq!(fs::read(root.join("hit.png")).unwrap(), data);
        fs::write(&asset, b"revision").unwrap();
        publish();
        prop_assert!(store().status().unwrap().to_string().contains("STALE"));
        prop_assert_eq!(store().put(&query("changed.png"), Some(&actor(driver))).unwrap()["hit"], false);
    })
    .runs(6)
    .property_id("P-TASK-1")
    .seed(0x0510_0135)
    .check();
}
