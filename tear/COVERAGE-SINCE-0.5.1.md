# Tear coverage since Baku 0.5.1

Audit base: `38427958` on `dev` (includes #247, #248, #249 and #250). `v0.5.1..v0.6.1` has 49 commits; `v0.6.1..38427958` has 61 more. The two ranges from the release tags overlap: **110 distinct commits**, including tooling and documentation.

Count one observable contract per row, not per PR, variant or generated case. **56 contract groups: 17 already covered, 39 added or strengthened**. `Base` means an existing direct check; `Added` means the relevant transition, boundary or negative control was missing or partial. Tests are `tear/tests/<file>.rs::function`; `host` names a `tear/run.sh --test` model in `tear/src`. Deployment-only work is listed separately.

## Through v0.6.1

| Status | Change | Direct check |
| --- | --- | --- |
| Base | #128, #159 parameter errors, typed flag coercion and fix hints | `pbt_cli::p_cli_3_typed_flag_coercion_every_command`, `pbt_cli::p_cli_4_errors_carry_a_hint`, `pbt_spec::p_spec_3_mutation_rejected_at_its_path` |
| Base | #142 pooled MCP sessions, idempotent retry and worker lifetime | `host::pooled`, `pbt_mcp::p_mcp_3_modern_metadata_is_checked_before_dispatch` |
| Base | #144, #150 idle sessions, job cancellation and recovery | `host::lifecycle`, `host::jobs`, `pbt_jobs::p_job_queue_model` |
| Base | #145, #158, #178 platform paths, configuration and filesystem confinement | `pbt_supervisor::p_sup_2_socket_paths`, `pbt_supervisor::p_sup_3_manager_paths`, `pbt_config::p_cfg_2_env_beats_file_beats_default`, `pbt_script::p_scr_3_fs_confinement_blocks_all_escapes_and_module_writes` |
| Base | #163 atomic scene edits, compact inspection, rollback and snapshot diffs | `host::script`, `host::snapshots`, `pbt_diff::p_diff_3_single_datablock_edits` |
| Added | #126, #154 script heap, object and array limits, clamps and overrides; #235 raised defaults | `pbt_scene::limits` |
| Added | #127, #166 enum-flag sets and unflushed Edit Mode geometry after a failed run | `pbt_scene::edit_mesh` |
| Added | #130, #132 content-addressed preview replacement and refused writes | `pbt_scene::preview_identity` |
| Added | #131, #136, #150 slot contention and release, CPU bypass, local/farm sharing | `pbt_farm::shared_slots`, `gpu_run_slot::a_gpu_run_waits_for_a_machine_slot_and_holds_it_while_its_command_runs` |
| Added | #135, #181 task assignment, once-only wait, put/status, renderer-keyed reuse and stale inputs | `pbt_tasks::task_recipe` |
| Added | #152, #164 vertex selection for smooth, Gaussian and transform; invalid index | `pbt_scene::vertex_masks` |
| Added | #153 inferred export format and conflict preserving the previous output | `pbt_scene::support_and_budget`, `host::export` |
| Added | #155 F-curve clobber warning vs correct key order | `pbt_scene::keyed_order` |
| Added | #156 evaluated geometry vs source mesh, RNA lifetimes | `pbt_scene::binary_rollback`, `host::script` |
| Added | #157 tracked native image save and rollback | `pbt_scene::binary_rollback` |
| Added | #171 MCP attachment budget ±1 byte, replacement envelopes and lost notifications | `pbt_mcp::reply_envelope` |
| Added | #175 warm renderer exact → light patch across copy-save → exact on reset | `pbt_scene::warm_save` |
| Added | #179 posted copy path, re-openability and digest; #241 Windows verbatim prefix | `pbt_scene::post_reload` |
| Added | #182 snapshot overwrite recovery vs outside edits, byte views and EOF | `pbt_scene::snapshot_bytes` |

## After v0.6.1

| Status | Change | Direct check |
| --- | --- | --- |
| Added | #187, #202 glTF triangle budget, texture downscale without live edits, meshopt fallback receipt | `pbt_scene::support_and_budget` |
| Base | #187, #209 contact sheet dimensions, labels and image statistics | `pbt_imaging::p_img_1_layout_and_labels`, `pbt_imaging::p_img_1_varied_tiles_in_cells`, `host::render_gpu` |
| Base | #188 portable histories, revision races, verified/repaired frames, incremental presentation | `mbt_edit::m_edit_project_history_and_presentation`, `pbt_edit::p_edit_1_portable_commits`, `pbt_edit::p_edit_2_revision_races`, `pbt_edit::p_edit_3_png_integrity`, `pbt_edit::p_edit_4_frame_closure`, `pbt_edit::p_edit_5_actual_scene_influence` |
| Base | #189 install, grants, search bounds, stale selectors, removal, tampering and zero MCP wire growth | `mbt_extensions::m_ext_lifecycle_state_machine`, `pbt_extensions::p_ext_2_search_bounds_ranking_and_query_required`, `pbt_extensions::p_ext_3_path_hygiene_and_tamper_fail_closed`, `pbt_extensions::p_ext_4_mcp_zero_token_byte_identity` |
| Added | #189 CLI install, mandatory query, list and remove across projects with conflicting package identities | `mbt_extensions::project_isolation` |
| Base | #190, #206 lease fences, signed grants, repair, cancellation, retries and worker loss | `pbt_farm::p_farm_2_lease_traces_and_fences`, `pbt_farm::farm_authority::p_farm_4_signed_grants_generations_and_revocation`, `pbt_farm::farm_cas::p_farm_6_cas_integrity`, `mbt_farm::m_farm_interleavings`, `mbt_farm::m_farm_sigkill` |
| Added | #191 support gap, flush, penetration and light cone direction | `pbt_scene::support_and_budget` |
| Added | #193, #195 sparse next-frame watchdog, first frame, queued, cached and encoding deadlines | `pbt_jobs::sparse_watchdog`, `pbt_edit::p_edit_4_frame_closure` |
| Added | #196 absence of startup-script operators on the linked library | `pbt_scene::post_reload`, `host::script` |
| Added | #200, #209 wireframe/Workbench and explicit EEVEE GPU previews, sheet vs still and restoration | `host::render_gpu` (Preview, Sheet), `pbt_scene::inspection_views`, `pbt_scene::warm_save` |
| Base | #207, #208 gas, liquid, coupled lifecycle, configuration, malformed input, MAC physics and watertight surfaces | `mbt_fluid_gpu::m_fluid_lifecycle_gpu_free`, `mbt_fluid_gpu::m_fluid_gpu_state_machine`, `mbt_fluid_gpu::m_fluid_v2_coupled_scenarios_and_watertightness`, `pbt_fluid_gpu::p_fluid_config_validation_and_vram_guardrails`, `pbt_fluid_gpu::p_fluid_gpu_physics_invariants`, `pbt_fluid_gpu::p_fluid_v2_physics_and_ergonomics_regressions` |
| Added | #209, #216, #226 typed materials, UVs, colors, subdivision readback, invalid buffers and rollback | `pbt_scene::binary_rollback` |
| Added | #210 numbered PNG order, holds, WAV sample trim, fade, pad refusal and decoded tail | `pbt_edit::conform_retake` |
| Added | #211, #235 streamed short reads at 64 GiB and +1, bounded reader, mixed GPU admission, ABI and CPU rejection | `pbt_farm::mixed_stream`, `pbt_farm::shared_slots` |
| Base | #213 `.bfluid` and OpenVDB binary formats, invalid records, sequence replay | `pbt_fluid_gpu::p_fluid_bfluid_roundtrip_and_fuzz_rejection`, `pbt_fluid_gpu::p_fluid_vdb_binary_invariants`, `pbt_fluid_gpu::p_fluid_v5_palette_conservation_and_cache` |
| Added | #216, #226, #229 absolute source outside writable root, byte roundtrip and double overwrite, successful rollback vs failed atomic run | `pbt_scene::binary_rollback`, `pbt_scene::snapshot_bytes` |
| Base | #227 rod rest frames, gravity, compliance, twist and convergence | `pbt_hair_gpu::p_hair_darboux`, `pbt_hair_gpu::p_hair_5`, `pbt_hair_gpu::p_hair_6`, `pbt_hair_gpu::p_hair_7`, `pbt_hair_gpu::p_hair_8`, `pbt_hair_gpu::p_hair_9`, `pbt_hair_gpu::p_hair_16` |
| Base | #227 swept garment, material followers, PC2, part width and band aperture | `pbt_hair_gpu::p_hair_sweep`, `pbt_hair_gpu::p_hair_14`, `pbt_hair_gpu::p_hair_17`, `pbt_hair_gpu::p_hair_pc2`, `pbt_hair_gpu::p_hair_18`, `pbt_hair_gpu::p_hair_19`, `pbt_hair_gpu::p_hair_20` |
| Added | #227 tied guide GPU solve: fixed roots, sag, length and permutation invariance | `pbt_hair_gpu::tied_guides` |
| Added | #228 disposable poses, single and multi-view success/refusal, dirty state, IDs and mirror revision | `pbt_scene::inspection_views` |
| Added | #229 shadow exhaustion vs ordinary warning, strict error retains published result | `pbt_console::shadow_policy` |
| Added | #211, #229 compositor interface/socket and link integrity across two reloads, session digest | `pbt_scene::post_reload` |
| Added | #229 still → sequence sibling detection, reload and deletion | `pbt_scene::sequence_inputs` |
| Base | #230, #232 moving gates, stain, spray, automatic receivers and smooth oblique wetting | `pbt_fluid_gpu::p_fluid_v3_moving_seal_stain_spray_and_optical_depth`, `pbt_fluid_gpu::p_fluid_v4_moving_seal_and_smooth_automatic_wetting`, `pbt_fluid_gpu::p_fluid_auto_receivers_cover_both_returns_and_back_not_polished_faces`, `pbt_fluid_gpu::p_fluid_subcell_diagonals_follow_euclidean_not_grid_distance` |
| Added | #235 AUTO fallback reason vs pinned CPU, OPTIX to OPENIMAGEDENOISE and scene restoration | `pbt_scene::cycles_policy` |
| Base | #236, #237 narrow-band FLIP, curvature smoothing, 512² shallow water, capillary wake and grout | `pbt_fluid_gpu::p_fluid_v4_narrow_band_and_geometric_smoothing`, `pbt_fluid_gpu::p_fluid_v4_capillary_wake_and_grout` |
| Base | #238, #239, #240 phase fractions, density/viscosity, dye, cache and thin-wall glass support | `pbt_fluid_gpu::p_fluid_v5_palette_conservation_and_cache`, `pbt_fluid_gpu::p_fluid_v5_hydrostatic_column_and_dye_lots`, `pbt_fluid_gpu::p_fluid_v54_glass_support` |
| Added | #236–#240, #245 all ten `LiquidPreset::ALL` entries, nested inheritance, `surface_scale:2`, 24 B/particle VRAM slope, foam-off allocation and blood spray exception | `pbt_fluid_gpu::layered_foam` |
| Added | #243 32/33 channel boundary and 1-in-10,000 cutoff, default/strict/off | `pbt_farm::p_farm_calibration_quantile` (extended), `mbt_farm::exhausted_calibration_stops_offers_for_this_run` |
| Added | #243 referenced `.bfluid` delivery; real numbered VDB payloads, offsets, repetition and missing samples | `pbt_farm::farm_fetch_includes_only_the_referenced_bfluid_samples`, `pbt_scene::vdb_transfer` |
| Base | #244 decoded AAC loudness, true peak, look-ahead limiting, dialogue mix and incremental masters | `pbt_edit::p_edit_13_studio_print`, `pbt_edit::p_edit_7_final_crest`, `pbt_edit::p_edit_10_aac_at_rational_endpoints` |
| Added | #244 dB trim, fades, silence precedence, dialogue hold across arbitrary block cuts, `take.add`/`take.pick` after conform and byte-identical reused GOP/AAC | `pbt_edit::stem_envelope`, `pbt_edit::conform_retake` |
| Added | #247 scheduled source, reset band invalidation and repeatable lake crest | `pbt_fluid_gpu::lake_reset` |
| Added | #116 failed tag listing even after partial output vs valid patch bump | `pbt_release::tag_failure` |
| Added | #223 recipe sensitivity, Ed25519 cache roundtrip, substitution, duplicate digest and failed scan | `pbt_release::signed_cache` runs the offline `tools/test-lib-cache.sh` fixture |
| Added | #203, #246 Linux/macOS codec ABI, architecture and missing library decisions | `pbt_release::codec_gate` |
| Added | #249 stable/dev manifest handling, check-only, Ed25519 and SHA-256 rejection, preservation of old bytes, activation, no-op and switch-back | `pbt_update::signed_update` |

## Boundaries and companion checks

- `cargo test --locked --manifest-path tear/Cargo.toml` is a separate workspace. Use `PBT_SEED` or the emitted `PBT_REPLAY` token. The GPU properties follow the suite's adapter check. `tear/run.sh` drives the host models; `tear/run.sh --gpu --test render_gpu` is separate. Run with the matching native libraries and edit codec bundle. Linux release controls require Bash, GNU tools, OpenSSL 3 and zstd.
- The 64 GiB test distinguishes declaration rejection from EOF without allocating 64 GiB. The foam oracle checks planned storage, not measured frame time. The updater uses published dev-39 checksums and signature, corrupt archive bytes and tiny local version directories. It tests activation and switch-back separately, not successful extraction of a production archive or recovery from every possible failure after activation.
- Source builds, distribution, credentials, mirror downloads and native loader/platform behavior remain build or integration checks: #145, #149, #160, #162, #165, #168, #176, #177, #183, #194, #196, #203, #217–#220, #225, #231, #233, #246, #250. `codec_gate` exercises the shell decisions with simulated inspection tools; it does not build a dylib or DLL. #248's persistent GPU volume-stack regression is `crates/ba-daemon/tests/cycles_volume_stack_shrink.rs::shrinking_volume_stack_across_persistent_frames_does_not_crash_gpu_worker`, not a Tear test.
- Related implementation details have narrower coverage here: #126/#201 built-in compilation timing, #131/#144 live VRAM reclamation, #156 exact evaluated-handle invalidation, #178 Windows cancellation, #187 alpha compositing, #193 worker stderr, #209/#216 time budgets and Metal defaults, #239/#245 native foam shading, and #247 scratch reuse. The rows above do not certify those paths.
- Inventory only: #104, #129, #161, #167, #180, #185, #186, #197, #205 test/build harness; #133, #141, #143, #147, #148, #170, #184, #192, #198, #199, #204, #215, #234 site, benchmarks, wording, guide, installer hints and release notes.
