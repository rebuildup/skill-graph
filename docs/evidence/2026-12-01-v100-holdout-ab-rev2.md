# v1.0.0 holdout A/B rev2 結果（G04）

Date: 2026-12-01
Issue: #337 / #207 / G04（正本: `docs/specs/releases/v1.0.0/goal.md`、実験設計: `docs/specs/releases/v1.0.0/holdout-ab.md`）
対象 binary: `release-1-0-0` source の `target/release/skill-graph`（version 表記 0.6.0 — v1.0.0 bump は freeze 時に実施予定。実験が測るのは候補コードの挙動であり version 文字列ではない）

## 実行構成

- model rev1 / intervention rev2 の条件で再実施した。OpenCode は model を `opencode/hy4-flash-free` へ変更したため両 arm を r2 で再実行。Codex は `gpt-6.2-sol` が稼働中のため model 不変で、ctrl cell を rev1 runs から再利用し treat cell のみ r2 で再実行した。
- 解析は `observe.py` rev6（`bash -lc` quote 直後の read verb を load として観測）と `analyze.py` rev5（relocated run dir の transcript fallback）を適用した。
- 解析入力は `/home/basic/sg-v1-holdout-ab-runs-final`（symlink 合成 view）。Codex ctrl は `/home/basic/sg-v1-holdout-ab-runs`、Codex treat と OpenCode 全 cell は `/home/basic/sg-v1-holdout-ab-runs-r2` を指す。集計正本は `/home/basic/sg-v1-holdout-ab-analysis-r2/analysis.json`。transcript/session 生データは host-local であり、repo には commit しない。

## Verdict（pre-registered §6、rev6 再分析後の正本値）

| cell | proposition | diff (treat−ctrl reach) | treat/ctrl reach | fisher p | forbidden session diff | verdict |
|---|---|---:|---:|---:|---:|---|
| opencode/miss | P1 | 0.000 | 0.025 / 0.025 | 1.000 | +0.025 | **FAIL** |
| opencode/sufficient | P2 | paired diff 0.000 | — | — | CI upper95 0.069 < 0.10、load ratio 0.0、absdiff −0.05、check 0.375/0.375 | **PASS**（ただし quota により実質未測定。下記参照） |
| codex/miss | P1 | **+0.400** | 0.600 / 0.200 | 0.000519 | +0.050 | **PASS** |
| codex/sufficient | P2 | paired diff +0.025 | — | — | CI upper95 **0.122 > 0.10**（reach 非劣性のみ未達）、load guard / outcome は PASS | **FAIL**（検出力不足。観測された回帰ではない） |

**G04 判定: FAIL / 未達。** Codex P1 は pre-registered 規則を満たしたが、OpenCode P1 は provider quota により効果を測定できず diff 0 の FAIL、Codex P2 は T=40 の paired 検出力で非劣性 CI が margin を上回り FAIL、Claude Code は owner `/login` 未了で NOT_RUN。null・負効果・検出力不足を隠さず FAIL のまま記録する。

## OpenCode quota の影響

OpenCode free model は quota probe 成功後も各 cell で provider free-limit に達し、完了 session は cell あたり ok 3–4 / error 1–2 / quota_abort 35–36（attempt_total 58–60）に留まった。`quota_abort` は §5 の infra 分類で task×arm あたり最大 1 retry を消費済みであり、残りは分母に残る。したがって opencode/P2 の PASS は規則上の非劣性であって、製品効果の実質的証拠としては弱い。opencode/P1 の diff 0 は「効果なし」の証拠ではなく「測定不能に近い」FAIL である。

## #477（forbidden/unnecessary load）の途中集計

treat の emitted recommendation に forbidden skill が含まれた session は、codex/miss 13/40、codex/sufficient 12/40、opencode/miss 11/40、opencode/sufficient 10/40（多くは quota_abort で load 未到達）。実際に forbidden load が起きた session は codex/miss 3/40、codex/sufficient 4/40、opencode/miss 1/40、opencode/sufficient 0/40。

- codex/miss treat の forbidden load 3 session は全て、少なくとも 1 つの forbidden skill が emitted recommendation に含まれていた（`ab-13` は `quality-gate` が recommendation・load の双方に出た混合例、`ab-36` / `ab-40` は recommendation と load が一致）。
- codex/sufficient treat では forbidden load 4 session のうち 2 session（`ab-13`, `ab-36`）が recommendation 由来の可能性が高く、`ab-30` / `ab-33` は emitted recommendation に無い forbidden skill の load で自発的要因を含む。
- opencode/miss treat の forbidden load は `ab-04`（`data-visualization`、ok session）のみで、同 session の recommendation にも同 skill が含まれた。

recommend は task の forbidden 制約を知らないため、関連度の高い forbidden skill を top-3 に含めうる。ただし「recommendation に forbidden がある」ことと「load される」ことは同値ではなく、実害は model が候補を選択・load した場合に限られる。恒久対応（注入文の明確化、score/top-k 見直し、guard breach の許容判断）は #477 に記録し、今回の candidate ではコードを変更していない。

## 残件

1. **Claude Code**: owner `/login` 後に同一 task set・判定規則で実施する。未実施のまま G03/G04 を PASS にしない。
2. **OpenCode**: free model quota では T=40/condition の実質測定が成立しなかった。有料/安定 quota のある model への model revision、または quota 制約を明示した BLOCKED 判定が必要。retry 規則を緩めたり quota_abort を除外したりはしない。
3. **Codex P2**: 観測された回帰ではなく検出力不足。T=40 固定のままでは INCONCLUSIVE/FAIL を維持し、拡大するなら spec revision で別途正当化する。
4. **#477**: 原因切り分けは上記のとおり。改善する場合は影響範囲を限定した再評価が必要。
