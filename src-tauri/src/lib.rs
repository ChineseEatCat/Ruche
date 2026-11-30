mod agent;
mod api;
mod deploy;
mod tools;
mod devmail;
mod dumps;
mod sqllog;
mod routes;
mod java;
mod routes_src;
mod testrun;
mod codesearch;
mod winpath;
mod webhooks;
mod setup;
mod supabase;
mod precheck;
mod presentation;
mod tunnels;
mod updater;
mod usage;
mod agenda;
mod apps;
mod backup;
mod databases;
mod display;
mod docker;
mod drop;
mod drive;
mod github;
mod lock;
mod gitops;
mod mcd;
mod node;
mod notes;
mod projects;
mod secrets;
mod services;
mod stats;
mod system;
mod terminal;
mod trash;
mod webspaces;
mod user_files;
mod vhosts;

/// Fichier JSON de données écrit d'un coup : fichier temporaire puis remplacement (atomique sur NTFS).
/// Une coupure pendant l'écriture laisse l'ancienne version, jamais un fichier vide ou coupé.
pub(crate) fn write_json<T: serde::Serialize + ?Sized>(path: &std::path::Path, value: &T) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(value).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // `ruche.exe agent …` : contexte de dev en JSON pour les assistants de code
    if let Some(code) = agent::entry() {
        std::process::exit(code);
    }
    // Ruche relancé en administrateur pour le seul fichier hosts
    if let Some(code) = vhosts::elevated_entry() {
        std::process::exit(code);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        // Sélecteur de fichier appelé depuis Rust uniquement (aucune permission dialog côté frontend)
        .plugin(tauri_plugin_dialog::init())
        // Raccourci global (Alt+Espace…) enregistré depuis Rust : aucune permission côté frontend
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        system::on_shortcut(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            user_files::save_user_file,
            user_files::read_user_file,
            user_files::delete_user_file,
            display::screen_info,
            display::set_window_size,
            webspaces::site_icon,
            services::ports_list,
            docker::docker_info,
            docker::docker_start_desktop,
            docker::docker_containers,
            docker::docker_action,
            docker::docker_logs,
            docker::docker_died,
            terminal::term_open,
            terminal::term_write,
            terminal::term_resize,
            terminal::term_close,
            system::system_get,
            system::ui_error_log,
            system::ui_error_read,
            system::ui_error_clear,
            backup::sync_state,
            backup::sync_push,
            deploy::deploy_get,
            deploy::deploy_set,
            deploy::deploy_plan,
            deploy::deploy_run,
            deploy::deploy_site_status,
            deploy::deploy_pick_key,
            system::system_set,
            system::app_quit,
            system::quit_cancel,
            system::network_online,
            tunnels::tunnel_config,
            tunnels::tunnel_set_provider,
            tunnels::tunnel_pick_ngrok,
            tunnels::tunnel_set_token,
            tunnels::tunnel_start,
            tunnels::tunnel_stop,
            tunnels::tunnel_list,
            tools::winget_status,
            tools::winget_install,
            tools::qr_code,
            databases::db_snapshots,
            databases::db_snapshot,
            databases::db_snapshot_delete,
            databases::db_snapshot_restore,
            databases::fake::db_fill_tables,
            databases::relations::db_relations,
            databases::fake::db_fill,
            databases::db_create_database,
            setup::project_import_git,
            setup::project_import_zip,
            setup::project_env_init,
            setup::project_migrate,
            setup::project_missing_deps,
            setup::project_use_devmail,
            setup::cleanup_scan,
            setup::cleanup_delete,
            setup::env_doctor,
            setup::php_enable_extension,
            supabase::supabase_state,
            supabase::supabase_action,
            supabase::supabase_env,
            supabase::supabase_connect,
            projects::project_export_zip,
            projects::project_error_tail,
            projects::project_open_at,
            projects::project_contributors,
            precheck::project_precheck,
            presentation::project_http_check,
            api::api_send,
            presentation::project_present,
            presentation::project_screenshots,
            presentation::project_site_check,
            dumps::dumps_start,
            dumps::dumps_stop,
            dumps::dumps_state,
            dumps::dumps_clear,
            routes::project_routes,
            java::java_installs,
            setup::project_env_missing,
            setup::project_env_complete,
            testrun::project_test_runners,
            testrun::project_tests,
            codesearch::code_search,
            winpath::path_report,
            winpath::path_user_set,
            winpath::path_user_undo,
            webhooks::webhooks_start,
            webhooks::webhooks_stop,
            webhooks::webhooks_state,
            webhooks::webhooks_clear,
            sqllog::sql_log_start,
            sqllog::sql_log_stop,
            sqllog::sql_log_state,
            agent::agent_exe,
            agent::agent_skill_status,
            agent::agent_skill_install,
            agent::agent_skill_remove,
            devmail::devmail_status,
            devmail::devmail_start,
            devmail::devmail_stop,
            devmail::devmail_list,
            devmail::devmail_get,
            devmail::devmail_delete,
            updater::update_check,
            updater::release_notes,
            usage::resource_usage,
            updater::update_install,
            projects::projects_pending,
            databases::project_env_db,
            gitops::project_git_behind,
            projects::project_deps_status,
            projects::project_install_deps,
            system::tray_set_favorites,
            agenda::agenda_list,
            agenda::agenda_add_url,
            agenda::agenda_add_file,
            agenda::agenda_update,
            agenda::agenda_remove,
            agenda::agenda_read,
            backup::config_bundle,
            backup::config_restore,
            backup::config_save,
            backup::config_load,
            backup::config_backup_info,
            databases::db_list,
            databases::db_save,
            databases::db_remove,
            databases::db_disconnect,
            databases::db_pick_file,
            databases::db_test,
            databases::db_schemas,
            databases::db_tables,
            databases::db_table,
            databases::db_query,
            databases::db_primary_key,
            databases::db_edit,
            databases::db_status,
            databases::db_export,
            databases::db_dump,
            databases::db_import,
            databases::db_copy_to_local,
            notes::notes_tree,
            notes::notes_pick_folder,
            notes::note_read,
            notes::note_write,
            notes::note_create,
            notes::note_rename,
            notes::note_trash,
            notes::notes_search,
            drive::drive_roots,
            drive::drive_list,
            drive::drive_search,
            drive::drive_open,
            drive::drive_reveal,
            node::node_installs,
            node::node_download,
            node::node_remove,
            projects::project_node,
            projects::projects_list,
            projects::project_add,
            projects::profile_forget,
            projects::project_clone,
            gitops::project_git_state,
            gitops::project_git_diff,
            gitops::project_git_commit,
            gitops::project_git_sync,
            gitops::project_git_checkout,
            gitops::project_git_init,
            setup::project_create,
            setup::project_ruche_apply,
            setup::project_ruche_write,
            gitops::project_git_conflicts,
            gitops::project_git_resolve,
            gitops::project_git_operation,
            gitops::project_git_stash,
            gitops::project_git_log,
            gitops::project_git_show,
            gitops::project_git_revert,
            gitops::project_git_restore,
            projects::projects_github,
            github::github_repo_detail,
            projects::project_update,
            vhosts::vhosts_apply,
            vhosts::https_status,
            vhosts::https_enable,
            vhosts::https_disable,
            github::github_status,
            github::github_set_client_id,
            github::github_login_start,
            github::github_login_wait,
            github::github_login_cancel,
            github::github_logout,
            github::github_repos,
            github::github_items,
            github::github_notifications,
            github::github_mark_read,
            projects::project_remove,
            projects::project_relocate,
            projects::project_inspect,
            projects::project_env_read,
            projects::project_env_write,
            projects::project_editors,
            projects::project_launch,
            projects::project_stop,
            projects::project_restart,
            projects::project_open_editor,
            projects::project_open_folder,
            projects::project_open_terminal,
            apps::apps_list,
            apps::apps_scan,
            apps::apps_add_exe,
            apps::app_icon,
            apps::launch_app,
            webspaces::show_web_space,
            webspaces::hide_web_space,
            webspaces::set_web_space_bounds,
            webspaces::web_space_navigate,
            webspaces::close_web_space,
            webspaces::suspend_web_space,
            webspaces::close_web_spaces,
            mcd::mcd_start,
            mcd::mcd_stop,
            stats::app_stats,
            drop::drop_apply,
            projects::project_set_links,
            trash::trash_list,
            trash::trash_put,
            trash::trash_restore,
            trash::trash_delete,
            lock::lock_status,
            lock::lock_windows,
            lock::lock_set_pin,
            lock::lock_check_pin,
            stats::stats_stop,
            projects::project_logs,
            projects::project_log_tail,
            services::services_config,
            services::services_detect,
            services::service_pick_binary,
            services::service_pick_dir,
            services::service_installs,
            services::service_set_binary,
            services::service_add,
            services::service_remove,
            services::service_releases,
            services::service_download,
            services::service_download_cancel,
            services::service_set_port,
            services::services_set_keep_running,
            services::service_status,
            services::service_logs,
            services::service_start,
            services::service_stop,
            services::service_restart,
            services::port_owner,
            services::kill_port_owner,
        ])
        .manage(services::Services::default())
        .manage(databases::Databases::default())
        .manage(terminal::Terminals::default())
        .manage(github::Login::default())
        .manage(drop::Dropped::default())
        .manage(lock::Attempts::default())
        .manage(tunnels::Tunnels::default())
        .manage(devmail::DevMail::default())
        // Fichiers déposés sur l'interface (les sites intégrés reçoivent eux-mêmes les leurs)
        .on_webview_event(|wv, e| {
            if let tauri::WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = e {
                if wv.label() == "main" {
                    drop::received(tauri::Manager::app_handle(wv), paths);
                }
            }
        })
        .on_window_event(system::on_window_event)
        .setup(|app| {
            services::init(app.handle());
            deploy::watch(app.handle());
            system::init(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            // Fermeture : arrêt propre des services (sauf option « laisser tourner »)
            if let tauri::RunEvent::Exit = event {
                sqllog::stop_on_exit(app);
            services::stop_all(app);
                terminal::close_all(app);
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn json_replaced_whole() {
        let f = std::env::temp_dir().join(format!("ruche-json-{}", std::process::id())).join("data.json");
        super::write_json(&f, &vec![1, 2, 3]).unwrap();
        super::write_json(&f, &vec![4]).unwrap();
        assert_eq!(serde_json::from_str::<Vec<u8>>(&std::fs::read_to_string(&f).unwrap()).unwrap(), vec![4]);
        assert!(!f.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }
}
