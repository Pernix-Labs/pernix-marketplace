// Fails the build when gzip (level 9) of the entry, a lazy group or a route exceeds its cap (B1, DS16, DS18).
import { existsSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { basename, extname, join, normalize, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

export const ENTRY_BUDGET = 43989;
export const ROUTE_BUDGET = 53248;
/**
 * Routes whose cap differs from ROUTE_BUDGET. Every cap's start, end and ruling (here and in CAPS):
 * docs/specs/2026-11-23-threads-docs-ui/closeout.md "Bundle caps"; caps added or raised by
 * docs/specs/2026-11-24-docs-reports-ui and 2026-11-25-api-switch tasks 1 and 4 are logged in their closeouts.
 * Raises by the P61 entry diet (lazy-only code moved off the entry) are logged in docs/specs/2026-11-25-entry-diet/closeout.md.
 * Caps raised by docs/specs/2026-11-25-api-switch-2 tasks 3-5 are logged in its closeout.
 * Caps raised by docs/specs/2026-11-27-spec-engine are logged in its closeout.
 * Caps raised by docs/specs/2026-11-28-migrate task 2 are logged in its closeout.
 * Caps added or raised by docs/specs/2026-11-28-assignee-ui are logged in its journal and closeout.
 * Caps raised by the 2026-11-28 axe-scans a11y fixes (entry +18 B, chunk hash churn) are listed in that PR body.
 * Caps raised by docs/specs/2026-11-28-auto-merge-default task 4 are listed in its commit body (DQ2).
 * docs/specs/2026-11-28-auto-merge-default review fix r2 (G1, G6 form code): /items/new 64538 -> 64593.
 * docs/specs/2026-11-28-auto-merge-default review fix r2 (G1, G6 form code): /items/:id/edit 64538 -> 64593.
 * docs/specs/2026-11-28-project-store task 2 (entry +34 B for 4 action texts): /board 41222 -> 41253, /items/new and /items/:id/edit 64593 -> 64632, /needs-you 47179 -> 47207, /project 48134 -> 48163, /system 50839 -> 50866.
 * Caps raised by docs/specs/2026-11-29-auto-approve-default task 4 are listed in its commit body.
 * Caps added or raised by docs/specs/2026-11-29-web-w5 are logged in its closeout, section 2.2.
 * docs/specs/2026-11-29-footprint-soak task 6 (footprint footer): /system 51328 -> 52112; hash churn only: /project 53823 -> 53827.
 * status-display-bugs (System page Orca "lists incomplete" and Sync headline texts in system/model.ts, shared with /project): /project 53833 -> 53949, /system 52112 -> 52227.
 * status-display-bugs review fix (O2 unread-hosts line, Sync login gap in system/model.ts +106 B; the rest is chunk-hash churn): /items/:id 61164 -> 61185, /items/:id/threads 67824 -> 67850, /items/:id/threads+compose 72625 -> 72656, /items/:id+stage 65728 -> 65749, /items/:id/docs 64751 -> 64776, /items/:id/reports 64150 -> 64166, /items/:id/attachments/:at 71375 -> 71395, /items/:id/attachments/:at+note 76384 -> 76404, /items/new 65245 -> 65270, /items/:id/edit 65245 -> 65270, /project 53949 -> 54083, /system 52227 -> 52354, /items/:id/assignments 66511 -> 66530.
 * docs/specs/2026-12-06-p119-types-cases task 6 (Task/Spike labels and rule texts on the entry; QA radio and Spike Accept bring Radio, TextField and controls.css into the item route; coordinator OK O1): entry 41098 -> 41273, /board 41426 -> 41602, /items/:id 61785 -> 64695, /items/:id/threads 67980 -> 70454, /items/:id/threads+compose 72783 -> 75256, /items/:id+stage 66347 -> 69261, /items/:id/docs 64852 -> 67768, /items/:id/reports 64253 -> 67167, /items/:id/attachments/:at 71569 -> 74483, /items/:id/attachments/:at+note 76573 -> 79488, /items/new 65281 -> 65767, /items/:id/edit 65281 -> 65767, /needs-you 47382 -> 47560, /project 54092 -> 54265, /system 52374 -> 52547, /items/:id/assignments 66611 -> 68000.
 * upload-safety-flake (useItem.set drops an out-of-order older command view): /items/:id 61118 -> 61164, /items/:id/threads 67780 -> 67824, /items/:id/threads+compose 72588 -> 72625, /items/:id+stage 65687 -> 65728, /items/:id/docs 64716 -> 64751, /items/:id/reports 64106 -> 64150, /items/:id/attachments/:at 71340 -> 71375, /items/:id/attachments/:at+note 76351 -> 76384, /items/new 65203 -> 65245, /items/:id/edit 65203 -> 65245, /items/:id/assignments 66465 -> 66511.
 * v0.0.4 e2e fixes (entry +13 B for 2 action texts "record a dispatch", "record the PR" and an agent shown without a model): entry 41085 -> 41098, /board 41416 -> 41426, /items/:id 61185 -> 61187, /items/:id/threads 67850 -> 67858, /items/:id/threads+compose 72656 -> 72660, /items/:id+stage 65749 -> 65750, /items/:id/reports 64166 -> 64174, /items/:id/attachments/:at 71395 -> 71397, /items/new 65270 -> 65272, /items/:id/edit 65270 -> 65272, /needs-you 47375 -> 47382, /project 54083 -> 54089, /system 52354 -> 52367, /items/:id/assignments 66530 -> 66538.
 * PR 77 merge of main (PR 76 one-off coordinator web on top of the v0.0.4 e2e texts; chunk-hash churn): /items/:id 61187 -> 61200, /items/:id/threads 67858 -> 67875, /items/:id/threads+compose 72660 -> 72683, /items/:id+stage 65750 -> 65766, /items/:id/docs 64776 -> 64790, /items/:id/reports 64174 -> 64186, /items/:id/attachments/:at 71397 -> 71416, /items/:id/attachments/:at+note 76404 -> 76426, /items/new 65272 -> 65281, /items/:id/edit 65272 -> 65281, /project 54089 -> 54092, /system 52367 -> 52374, /items/:id/assignments 66538 -> 66549.
 * fix-web-e2e (E12 doc typography in item.css, E13 Attachments version history): /items/:id 61185 -> 61782, /items/:id/threads 67850 -> 67970, /items/:id/threads+compose 72656 -> 72773, /items/:id+stage 65749 -> 66341, /items/:id/docs 64776 -> 64855, /items/:id/reports 64166 -> 64248, /items/:id/attachments/:at 71395 -> 71571, /items/:id/attachments/:at+note 76404 -> 76580, /items/:id/assignments 66530 -> 66615.
 * fix-web-e2e merge of main #76 (One-Off coordinator texts in Details.tsx, AutoMergeDefault.tsx and shared modules): /items/:id 61782 -> 61801, /items/:id/threads 67970 -> 67986, /items/:id/threads+compose 72773 -> 72794, /items/:id+stage 66341 -> 66365, /items/:id/docs 64855 -> 64873, /items/:id/reports 64248 -> 64268, /items/:id/attachments/:at 71571 -> 71592, /items/:id/attachments/:at+note 76580 -> 76601, /system 52354 -> 52357, /items/:id/assignments 66615 -> 66633.
 * fix-web-e2e merge of main #77 (v0.0.4 e2e texts on main plus this PR's E12 item.css and E13 version history; measured on the merged tree): /items/:id 61200 -> 61785, /items/:id/threads 67875 -> 67980, /items/:id/threads+compose 72683 -> 72783, /items/:id+stage 65766 -> 66347, /items/:id/docs 64790 -> 64852, /items/:id/reports 64186 -> 64253, /items/:id/attachments/:at 71416 -> 71569, /items/:id/attachments/:at+note 76426 -> 76573, /items/:id/assignments 66549 -> 66611.
 * v0.0.6 e2e round 2 (R2-4 flag text "The PR conflicts with its base." in text/flags.ts): /items/:id 61785 -> 61815, /items/:id/threads 67980 -> 68014, /items/:id/threads+compose 72783 -> 72816, /items/:id+stage 66347 -> 66376, /items/:id/docs 64852 -> 64887, /items/:id/reports 64253 -> 64283, /items/:id/attachments/:at 71569 -> 71605, /items/:id/attachments/:at+note 76573 -> 76614, /items/:id/assignments 66611 -> 66640.
 * docs/specs/2026-12-06-p119-types-cases task 17 (foreman msg_066f6beef35e; entry +65 B for the merge action and pre-failure texts in text/rules.ts, PR merge card in stages.tsx): entry 41098 -> 41163, /board 41426 -> 41492, /items/:id 61785 -> 61957, /items/:id/threads 67980 -> 68160, /items/:id/threads+compose 72783 -> 72965, /items/:id+stage 66347 -> 66675, /items/:id/docs 64852 -> 65036, /items/:id/reports 64253 -> 64430, /items/:id/attachments/:at 71569 -> 71753, /items/:id/attachments/:at+note 76573 -> 76762, /items/new 65281 -> 65354, /items/:id/edit 65281 -> 65354, /needs-you 47382 -> 47453, /project 54092 -> 54158, /system 52374 -> 52437, /items/:id/assignments 66611 -> 66785.
 * docs/specs/2026-12-06-p119-types-cases P3 merge of origin/main #82 (merge confirm copy in confirm.tsx; measured on the merged tree): /items/:id 61957 -> 61961, /needs-you 47453 -> 47454, /items/:id/assignments 66785 -> 66787.
 * P119 P1 task 8 merge of main #81 (P1 Task/Spike texts on top of main's R2-4 flag text; chunk-hash churn, no new imports; coordinator ruling msg_da9c5c6f73eb O1, 2026-12-06): /board 41602 -> 41603, /items/:id 64725 -> 64729, /items/:id/threads+compose 75289 -> 75294, /items/:id+stage 69290 -> 69292, /items/new 65767 -> 65779, /items/:id/edit 65767 -> 65779, /needs-you 47560 -> 47569, /project 54265 -> 54275, /system 52547 -> 52551.
 * P119 P1 task 8 merge of main #82 (confirm.tsx copy, chunk-hash churn, no new imports; coordinator ruling msg_00113c8abbd8, 2026-12-06): entry 41273 -> 41274.
 * P119 P1 merge of main #84 and #86 (P3 merge texts and PR merge card on top of P1 Task/Spike texts; no new imports; foreman ruling msg_8b9808f79e1c, 2026-12-06): entry 41274 -> 41340, /board 41603 -> 41669, /items/:id 64729 -> 64867, /items/:id/threads 70488 -> 70624, /items/:id/threads+compose 75294 -> 75430, /items/:id+stage 69292 -> 69576, /items/:id/docs 67803 -> 67935, /items/:id/reports 67197 -> 67331, /items/:id/attachments/:at 74519 -> 74654, /items/:id/attachments/:at+note 79529 -> 79661, /items/new 65779 -> 65850, /items/:id/edit 65779 -> 65850, /needs-you 47569 -> 47638, /project 54275 -> 54330, /system 52551 -> 52612, /items/:id/assignments 68029 -> 68128.
 * P119 P2 task 12 (Test cases label, doc lists and pips, test-cases rule and pre texts, Task Auto Approve, QA rows by case id; no new imports; foreman ruling msg_8b9808f79e1c, 2026-12-06): entry 41340 -> 41468, /board 41669 -> 41799, /items/:id 64867 -> 65025, /items/:id/threads 70624 -> 70779, /items/:id/threads+compose 75430 -> 75583, /items/:id+stage 69576 -> 69929, /items/:id/docs 67935 -> 68191, /items/:id/reports 67331 -> 67588, /items/:id/attachments/:at 74654 -> 74899, /items/:id/attachments/:at+note 79661 -> 79904, /items/new 65850 -> 66193, /items/:id/edit 65850 -> 66193, /needs-you 47638 -> 47768, /project 54330 -> 54473, /system 52612 -> 52745, /items/:id/assignments 68128 -> 68289.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): entry 41468 -> 41489.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /board 41799 -> 41819.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id 65061 -> 65114.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id/threads 70816 -> 70866.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id/threads+compose 75620 -> 75672.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id+stage 69996 -> 70044.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id/docs 68257 -> 68300.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id/reports 67645 -> 68690.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id/attachments/:at 74952 -> 74996.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id/attachments/:at+note 79963 -> 80005.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/new 66197 -> 66202.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id/edit 66197 -> 66202.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /needs-you 47768 -> 47786.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /project 54473 -> 55457.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /system 52748 -> 52764.
 * docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): /items/:id/assignments 68329 -> 69355.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /board 41819 -> 41829.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id 65114 -> 65131.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id/threads 70866 -> 70885.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id/threads+compose 75672 -> 75690.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id+stage 70044 -> 70060.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id/docs 68300 -> 68327.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id/reports 68690 -> 68788.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id/attachments/:at 74996 -> 75020.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id/attachments/:at+note 80005 -> 80027.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/new 66202 -> 66222.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id/edit 66202 -> 66222.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /needs-you 47786 -> 47798.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /project 55457 -> 55522.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /system 52764 -> 52775.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): /items/:id/assignments 69355 -> 69440.
 * docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): entry 41489 -> 41499.
 * docs/specs/2026-12-06-p110-web-ui P2 (markdown stylesheet) (markdown.css chunk adds one preload path to the entry, MarkdownHtml table scroll wrapper; merge of main #98 P4; coordinator ruling msg_435b3e857ed8, foreman pre-approval): entry 41499 -> 41506, /board 41829 -> 41835, /items/:id 65131 -> 65997, /items/:id/threads 70885 -> 71749, /items/:id/threads+compose 75690 -> 76554, /items/:id+stage 70060 -> 70927, /items/:id/docs 68327 -> 69184, /items/:id/reports 68788 -> 69643, /items/:id/attachments/:at 75020 -> 75890, /items/:id/attachments/:at+note 80027 -> 80898, /items/new 66222 -> 67347, /items/:id/edit 66222 -> 67347, /needs-you 47798 -> 47801, /project 55522 -> 56659, /items/:id/assignments 69440 -> 70295.
 * docs/specs/2026-12-06-p110-web-ui P1 (board height, note "+"): /items/:id/attachments/:at 74952 -> 75140, /items/:id/attachments/:at+note 79963 -> 80148.
 * docs/specs/2026-12-06-p110-web-ui P1 review rework (board columns min-height 240px in entry board.css, foreman pre-approved entry raise; "+" clears on a text click and focuses the new note): entry 41468 -> 41480, /board 41799 -> 41811, /items/:id 65061 -> 65078, /items/:id/threads 70816 -> 70830, /items/:id/threads+compose 75620 -> 75636, /items/:id+stage 69996 -> 70005, /items/:id/docs 68257 -> 68268, /items/:id/reports 67645 -> 67660, /items/:id/attachments/:at 75140 -> 75204, /items/:id/attachments/:at+note 80148 -> 80270, /items/new 66197 -> 66207, /items/:id/edit 66197 -> 66207, /needs-you 47768 -> 47781, /project 54473 -> 54479, /system 52748 -> 52758, /items/:id/assignments 68329 -> 68343.
 * docs/specs/2026-12-06-p110-web-ui P1 CI fix (a keyup settles by comparing the DOM selection, not on the async selectionchange; pre-approved raise): /items/:id/attachments/:at 75204 -> 75301, /items/:id/attachments/:at+note 80270 -> 80369.
 * docs/specs/2026-12-06-p110-web-ui P1 (board height, note "+") merge of main #98 (P4 path links on top of P1; no new imports; foreman pre-approved raise): entry 41499 -> 41500, /items/:id/attachments/:at 75020 -> 75316, /items/:id/attachments/:at+note 80027 -> 80375.
 * docs/specs/2026-12-06-p110-web-ui P5 (terminal focus links) (TermLink and Who on handles, MarkdownHtml handle upgrade; entry: lazy-preload map and chunk-hash churn, no new static import; foreman pre-approved raise, coordinator msg_24b3e0485ce7): entry 41500 -> 41517, /board 41829 -> 41847, /items/:id 65131 -> 66551, /items/:id/threads 70885 -> 72348, /items/:id/threads+compose 75690 -> 77153, /items/:id+stage 70060 -> 71479, /items/:id/docs 68327 -> 69750, /items/:id/reports 68788 -> 69417, /items/:id/attachments/:at 75316 -> 76830, /items/:id/attachments/:at+note 80375 -> 81894, /items/new 66222 -> 67505, /items/:id/edit 66222 -> 67505, /needs-you 47798 -> 47821, /project 55522 -> 56208, /system 52775 -> 52796, /items/:id/assignments 69440 -> 70102.
 * PR 95 (v0.0.8 e2e round 4 R4-7 review-on-head pre and failure texts, review rework F1 `head-required` rule text; no new imports, the rest is chunk-hash churn; measured on the tree merged with main #96 and #98): entry 41500 -> 41546, /board 41829 -> 41876, /items/:id 65131 -> 65178, /items/:id/threads 70885 -> 70930, /items/:id/threads+compose 75690 -> 75734, /items/:id+stage 70060 -> 70103, /items/:id/docs 68327 -> 68370, /items/:id/reports 68788 -> 68827, /items/:id/attachments/:at 75316 -> 75414, /items/:id/attachments/:at+note 80375 -> 80479, /items/new 66222 -> 66282, /items/:id/edit 66222 -> 66282, /needs-you 47798 -> 47844, /project 55522 -> 55571, /system 52775 -> 52822, /items/:id/assignments 69440 -> 69483.
 * docs/specs/2026-12-06-p110-web-ui P2 (markdown stylesheet) merge of main #95 and #101 (v0.0.9) on top of P2; no new imports; foreman pre-approved raise: entry 41546 -> 41572, /board 41876 -> 41902, /items/:id 65178 -> 66080, /items/:id/threads 70930 -> 71835, /items/:id/threads+compose 75734 -> 76639, /items/:id+stage 70103 -> 71005, /items/:id/docs 68370 -> 69269, /items/:id/reports 68827 -> 69729, /items/:id/attachments/:at 75414 -> 76327, /items/:id/attachments/:at+note 80479 -> 81392, /items/new 66282 -> 67442, /items/:id/edit 66282 -> 67442, /needs-you 47844 -> 47871, /project 55571 -> 56740, /system 52822 -> 52853, /items/:id/assignments 69483 -> 70387.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /board 41829 -> 41999.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id 65131 -> 65325.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id/threads 70885 -> 71080.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id/threads+compose 75690 -> 75885.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id+stage 70060 -> 70253.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id/docs 68327 -> 68904.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id/reports 68788 -> 68975.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id/attachments/:at 75020 -> 75207.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id/attachments/:at+note 80027 -> 80216.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/new 66222 -> 66399.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id/edit 66222 -> 66399.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /needs-you 47798 -> 47969.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /project 55522 -> 55702.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /system 52775 -> 52951.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): /items/:id/assignments 69440 -> 69630.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog) (foreman pre-approved entry raise): entry 41499 -> 41670.
 * docs/specs/2026-12-06-p110-web-ui P3 (docs dialog) merge of main #96 P1, #97 P2, #95, #100, #101, #102 (v0.0.9) on top of P3; no new imports; foreman pre-approved raise: entry 41572 -> 41737, /board 41902 -> 42065, /items/:id 66080 -> 66236, /items/:id/threads 71835 -> 71991, /items/:id/threads+compose 76639 -> 76795, /items/:id+stage 71005 -> 71160, /items/:id/docs 69269 -> 69806, /items/:id/reports 69729 -> 69885, /items/:id/attachments/:at 76327 -> 76472, /items/:id/attachments/:at+note 81392 -> 81533, /items/new 67442 -> 67579, /items/:id/edit 67442 -> 67579, /needs-you 47871 -> 48028, /project 56740 -> 56888, /system 52853 -> 53004, /items/:id/assignments 70387 -> 70535.
 * docs/specs/2026-12-06-p110-web-ui P5 (terminal focus links) merge of main #97 P2 and #99 P3 on top of P5 (one MarkdownHtml effect: wrapTables, upgradeHandles, onTermClick; focus try_lock and Who endsWith guard are daemon or tiny; no new imports; entry 41728 within budget 41737; foreman pre-approved raise): /items/:id 66236 -> 67367, /items/:id/threads 71991 -> 73148, /items/:id/threads+compose 76795 -> 77952, /items/:id+stage 71160 -> 72295, /items/:id/docs 69806 -> 70951, /items/:id/reports 69885 -> 70229, /items/:id/attachments/:at 76472 -> 77642, /items/:id/attachments/:at+note 81533 -> 82705, /items/new 67579 -> 68572, /items/:id/edit 67579 -> 68572, /project 56888 -> 57271, /items/:id/assignments 70535 -> 70913; groups form/FormPage.tsx 25870 -> 26844, item/ItemPage.tsx 21354 -> 22488, threads/ThreadsTab.tsx 11853 -> 11946, threads/Composer.tsx 7712 -> 7907, docs/DocsTab.tsx 8617 -> 9310, reports/ReportsTab.tsx 8093 -> 8292, annotate/AnnotateView.tsx 15157 -> 16758, annotate/NoteEditor.tsx 7469 -> 7638, item/changes.tsx 2148 -> 3632, project/ProjectPage.tsx 15168 -> 15543, project/CharterEditor.tsx 6342 -> 7331, assign/AssignTab.tsx 12583 -> 13417.
 * v0.0.9 e2e round 5 (R5-1 flag reason ci-auth: its text in text/flags.ts plus cases in needs/model.ts and item/Header.tsx; measured on main 578689ce): src/form/FormPage.tsx 26844 -> 26855, src/item/ItemPage.tsx 22488 -> 22525, src/threads/ThreadsTab.tsx 11946 -> 11955, src/threads/Composer.tsx 7907 -> 7910, src/docs/DocsTab.tsx 9310 -> 9319, src/reports/ReportsTab.tsx 8292 -> 8300, src/annotate/AnnotateView.tsx 16758 -> 16770, src/item/changes.tsx 3632 -> 3637, src/needs/NeedsPage.tsx 6300 -> 6306, src/project/ProjectPage.tsx 15543 -> 15552, src/project/History.tsx 896 -> 897, src/assign/AssignTab.tsx 13417 -> 13433, /items/:id 67367 -> 67407, /items/:id/threads 73148 -> 73185, /items/:id/threads+compose 77952 -> 77989, /items/:id+stage 72295 -> 72338, /items/:id/docs 70951 -> 70992, /items/:id/reports 70229 -> 70269, /items/:id/attachments/:at 77642 -> 77685, /items/:id/attachments/:at+note 82705 -> 82747, /items/new 68572 -> 68579, /items/:id/edit 68572 -> 68579, /needs-you 48028 -> 48030, /project 57271 -> 57276, /items/:id/assignments 70913 -> 70950.
 * Upload-focus fixes on main #116 (B1 Composer adds upload rows at paste time, +48 B; B2 one board FilterBar across loading and loaded, entry within budget; the rest is chunk-hash churn; coordinator ruling msg_8e19d7d5bf9d): src/threads/ThreadsTab.tsx 11955 -> 11956, src/threads/Composer.tsx 7910 -> 7958, /items/:id/threads 73186 -> 73187, /items/:id/threads+compose 77989 -> 78039.
 * fix-reply-editor (Retry reloads when the compose chunk is gone after an update, copy-and-reload text when a reply holds text; resolved-thread hint under the read-only Reply box; coordinator ruling msg_219ba6c90b3b): src/threads/ThreadsTab.tsx 11956 -> 12092, /items/:id/threads 73187 -> 73314, /items/:id/threads+compose 78039 -> 78156.
 * fix-reply-editor review fixes (resolved-thread hint and no placeholder in the loaded Composer too; offline Retry keeps Retry instead of reloading; stages.tsx is chunk-hash churn; coordinator approved exact measured raises): src/threads/ThreadsTab.tsx 12092 -> 12164, src/threads/Composer.tsx 7958 -> 7962, src/item/stages.tsx 4935 -> 4937, /items/:id/threads 73314 -> 73395, /items/:id/threads+compose 78156 -> 78252.
 * docs/specs/2026-12-10-web-nav task 1 (P1 F1 fix: projectKey in text/labels.ts on the entry, no new import; Breadcrumb step without href is plain text; ProjectPage "Project not found"; coordinator msg_9e780d818546): entry 41737 -> 41767, src/form/FormPage.tsx 26864 -> 26890, src/item/ItemPage.tsx 22525 -> 22564, src/threads/ThreadsTab.tsx 12164 -> 12186, src/threads/Composer.tsx 7962 -> 7964, src/docs/DocsTab.tsx 9330 -> 9331, src/item/stages.tsx 4937 -> 4941, src/item/confirm.tsx 5009 -> 5014, src/project/ProjectPage.tsx 15558 -> 15648, src/project/CharterEditor.tsx 7334 -> 7336, src/project/History.tsx 897 -> 901, src/assign/AssignTab.tsx 13441 -> 13442, /board 42065 -> 42097, /items/:id 67407 -> 67489, /items/:id/threads 73395 -> 73492, /items/:id/threads+compose 78252 -> 78349, /items/:id+stage 72339 -> 72430, /items/:id/docs 71004 -> 71084, /items/:id/reports 70278 -> 70349, /items/:id/attachments/:at 77690 -> 77766, /items/:id/attachments/:at+note 82757 -> 82830, /items/new 68598 -> 68657, /items/:id/edit 68598 -> 68657, /needs-you 48041 -> 48072, /project 57292 -> 57415, /system 53011 -> 53016, /items/:id/assignments 70961 -> 71034.
 * docs/specs/2026-12-10-web-nav task 2 (P2 routes /projects, /projects/:key, /project redirect and Projects nav in routes.ts on the entry, no new import; ProjectsList and LegacyProject in the project chunk; caps at measured size): entry 41767 -> 41818, src/form/FormPage.tsx 26890 -> 26894, src/item/ItemPage.tsx 22564 -> 22569, src/threads/Composer.tsx 7964 -> 7966, src/project/ProjectPage.tsx 15648 -> 15990, /board 42097 -> 42147, /items/:id 67489 -> 67538, /items/:id/threads 73492 -> 73546, /items/:id/threads+compose 78349 -> 78406, /items/:id+stage 72430 -> 72472, /items/:id/docs 71084 -> 71120, /items/:id/reports 70349 -> 70398, /items/:id/attachments/:at 77766 -> 77793, /items/:id/attachments/:at+note 82830 -> 82858, /items/new 68657 -> 68712, /items/:id/edit 68657 -> 68712, /needs-you 48072 -> 48125, /projects (new, /project cap 57415) -> 57808, /projects/:key (was /project 57415) -> 57808, /system 53016 -> 53060, /items/:id/assignments 71034 -> 71088.
 * docs/specs/2026-12-10-web-nav task 1 rework (plain-text crumb uses --ink-2 for WCAG AA, chevron stays --ink-3; CSS on the entry): entry 41767 -> 41772, /board 42097 -> 42100, /needs-you 48072 -> 48075.
 * docs/specs/2026-12-10-web-nav merge of avataraps/spec-nav (P1 crumb rework) into P2 task 2, caps at measured size on the merged tree: entry 41818 -> 41823, /board 42147 -> 42152, /needs-you 48125 -> 48127.
 * fix-qa-card (Task QA row without Undeclared, sr-only Radio legend, one-line Approvals triggers; no new imports; the rest is chunk-hash churn; foreman approved exact measured raises): /items/:id 67407 -> 67570, /items/:id/threads 73395 -> 73561, /items/:id/threads+compose 78252 -> 78426, /items/:id+stage 72339 -> 72509, /items/:id/docs 71004 -> 71166, /items/:id/reports 70278 -> 70443, /items/:id/attachments/:at 77690 -> 77854, /items/:id/attachments/:at+note 82757 -> 82917, /items/new 68598 -> 68618, /items/:id/edit 68598 -> 68618, /system 53011 -> 53027, /items/:id/assignments 70961 -> 71113.
 * Merge of main #125 into docs/specs/2026-12-10-web-nav P1 (caps were the max of both sides; raised to the measured merged build, no new code): src/form/FormPage.tsx 26890 -> 26923, src/item/ItemPage.tsx 22678 -> 22709, src/item/stages.tsx 4941 -> 4942, src/item/confirm.tsx 5018 -> 5027, src/needs/NeedsPage.tsx 6307 -> 6308, src/project/dialogs.tsx 3525 -> 3528, src/assign/AssignTab.tsx 13442 -> 13453, /board 42100 -> 42102, /items/:id 67570 -> 67637, /items/:id/threads 73561 -> 73642, /items/:id/threads+compose 78426 -> 78497, /items/:id+stage 72509 -> 72579, /items/:id/docs 71166 -> 71232, /items/:id/reports 70443 -> 70497, /items/:id/attachments/:at 77854 -> 77910, /items/:id/attachments/:at+note 82917 -> 82973, /items/new 68657 -> 68694, /items/:id/edit 68657 -> 68694, /needs-you 48075 -> 48079, /project 57415 -> 57416, /system 53027 -> 53036, /items/:id/assignments 71113 -> 71188.
 * docs/specs/2026-12-10-web-nav P1 review nit (item and form crumb label is the project name itself, projectLabel import dropped; the raise is chunk-hash churn): src/item/ItemPage.tsx 22709 -> 22713.
 * Merge of main (#126 P1 squash 9703c90d, #125) into docs/specs/2026-12-10-web-nav P2 (caps were the max of both sides; moved caps set to the measured merged build, no new code; values versus main): src/form/FormPage.tsx 26923 -> 26924, src/item/approvals.tsx 3314 -> 3318, src/needs/NeedsPage.tsx 6308 -> 6311, src/project/ProjectPage.tsx 15648 -> 15991, /board 42102 -> 42150, /items/:id 67637 -> 67684, /items/:id/threads 73642 -> 73694, /items/:id/threads+compose 78497 -> 78556, /items/:id+stage 72579 -> 72622, /items/:id/docs 71232 -> 71267, /items/:id/reports 70497 -> 70542, /items/:id/attachments/:at 77910 -> 77943, /items/:id/attachments/:at+note 82973 -> 83008, /items/new 68694 -> 68745, /items/:id/edit 68694 -> 68745, /needs-you 48079 -> 48132, /projects (new, /project 57416) -> 57812, /projects/:key (new, /project 57416) -> 57812, /system 53036 -> 53083, /items/:id/assignments 71188 -> 71234, entry 41772 -> 41821.
 * docs/specs/2026-12-10-web-nav P2 review fixes (projectHref and keyOf in text/labels.ts on the entry, project TABS shared with LegacyProject; caps at measured size): entry 41821 -> 41956, src/project/ProjectPage.tsx 15991 -> 16000, /board 42150 -> 42285, /items/:id 67684 -> 67819, /items/:id/threads 73694 -> 73822, /items/:id/threads+compose 78556 -> 78684, /items/:id+stage 72622 -> 72756, /items/:id/docs 71267 -> 71397, /items/:id/reports 70542 -> 70677, /items/:id/attachments/:at 77943 -> 78057, /items/:id/attachments/:at+note 83008 -> 83117, /items/new 68745 -> 68848, /items/:id/edit 68745 -> 68848, /needs-you 48132 -> 48259, /projects 57812 -> 57956, /projects/:key 57812 -> 57956, /system 53083 -> 53218, /items/:id/assignments 71234 -> 71362.
 * docs/specs/2026-12-10-web-nav task 3 (P3 board query in the URL: new board/query.ts on the entry, router view restore, BoardPage URL filters; coordinator ruling msg_a79b6db145c1 O1): entry 41823 -> 42699, src/form/FormPage.tsx 26894 -> 26919, src/threads/Composer.tsx 7966 -> 7969, src/attach/AttachmentsCard.tsx 3456 -> 3459, src/project/ProjectPage.tsx 15990 -> 16000, src/assign/AssignTab.tsx 13442 -> 13443, /board 42152 -> 43030, /items/:id 67538 -> 68412, /items/:id/threads 73546 -> 74409, /items/:id/threads+compose 78406 -> 79270, /items/:id+stage 72472 -> 73347, /items/:id/docs 71120 -> 71998, /items/:id/reports 70398 -> 71272, /items/:id/attachments/:at 77793 -> 78671, /items/:id/attachments/:at+note 82858 -> 83734, /items/new 68712 -> 69618, /items/:id/edit 68712 -> 69618, /needs-you 48127 -> 49006, /projects 57808 -> 58699, /projects/:key 57808 -> 58699, /system 53060 -> 53939, /items/:id/assignments 71088 -> 71951.
 * docs/specs/2026-12-10-web-nav task 3 review fixes (router saves the entry left by popstate in keyed entries, bounded scroll-restore retry, bare /board resolves to the stored query, legacy migration gated; on the entry; caps at measured size): entry 42699 -> 42930, src/form/FormPage.tsx 26919 -> 26935, src/move/dialogs.tsx 4014 -> 4022, src/project/ProjectPage.tsx 16000 -> 16001, src/assign/AssignTab.tsx 13443 -> 13457, /board 43030 -> 43260, /items/:id 68412 -> 68642, /items/:id/threads 74409 -> 74631, /items/:id/threads+compose 79270 -> 79488, /items/:id+stage 73347 -> 73583, /items/:id/docs 71998 -> 72222, /items/:id/reports 71272 -> 71497, /items/:id/attachments/:at 78671 -> 78891, /items/:id/attachments/:at+note 83734 -> 83952, /items/new 69618 -> 69865, /items/:id/edit 69618 -> 69865, /needs-you 49006 -> 49233, /projects 58699 -> 58931, /projects/:key 58699 -> 58931, /system 53939 -> 54174, /items/:id/assignments 71951 -> 72198.
 * Merge of main (#127 P2 squash 3fc48a7b, with its review fixes) into docs/specs/2026-12-10-web-nav P3 (caps were the max of both sides; moved caps set to the measured merged build, no new code; values versus main): src/form/FormPage.tsx 26924 -> 26933, src/item/ItemPage.tsx 22713 -> 22725, src/move/MoveTo.tsx 6651 -> 6662, src/move/dialogs.tsx 4015 -> 4026, src/attach/AttachmentsCard.tsx 3456 -> 3456, src/item/stages.tsx 4942 -> 4948, src/item/approvals.tsx 3318 -> 3320, src/item/confirm.tsx 5027 -> 5031, src/project/ProjectPage.tsx 16000 -> 15998, src/assign/AssignTab.tsx 13453 -> 13451, /board 42285 -> 43387, /items/:id 67819 -> 68944, /items/new 68848 -> 69992, /items/:id/edit 68848 -> 69992, /items/:id/threads 73822 -> 74938, /items/:id/threads+compose 78684 -> 79800, /items/:id+stage 72756 -> 73892, /items/:id/docs 71397 -> 72530, /items/:id/reports 70677 -> 71802, /items/:id/attachments/:at 78057 -> 79198, /items/:id/attachments/:at+note 83117 -> 84260, /needs-you 48259 -> 49360, /projects 57956 -> 59057, /projects/:key 57956 -> 59057, /system 53218 -> 54317, /items/:id/assignments 71362 -> 72498, entry 41956 -> 43059.
 * docs/specs/2026-12-10-web-nav P3 #127 review comments (PARAM.key counts decoded bytes up to the daemon's 256-byte Orca id cap; keyOf moved from text/labels.ts on the entry to project/text.ts in the project chunk; caps at measured size): src/reports/ReportsTab.tsx 8310 -> 8316, src/project/ProjectPage.tsx 15998 -> 16012, /board 43387 -> 43354, /items/:id 68944 -> 68844, /items/new 69992 -> 69898, /items/:id/edit 69992 -> 69898, /items/:id/threads 74938 -> 74827, /items/:id/threads+compose 79800 -> 79685, /items/:id+stage 73892 -> 73778, /items/:id/docs 72530 -> 72435, /items/:id/reports 71802 -> 71733, /items/:id/attachments/:at 79198 -> 79111, /items/:id/attachments/:at+note 84260 -> 84169, /needs-you 49360 -> 49326, /projects 59057 -> 59036, /projects/:key 59057 -> 59036, /system 54317 -> 54265, /items/:id/assignments 72498 -> 72400, entry 43059 -> 43024.
 * docs/specs/2026-12-10-web-nav P3 filters flake fix (BoardPage stores the query in a layout effect so a deferred store cannot undo a clear; caps at measured size): entry 43024 -> 43027, src/reports/ReportsTab.tsx 8316 -> 8329, src/project/ProjectPage.tsx 16012 -> 16020, /board 43354 -> 43358, /items/:id 68844 -> 68862, /items/:id/threads 74827 -> 74849, /items/:id/threads+compose 79685 -> 79706, /items/:id+stage 73778 -> 73806, /items/:id/docs 72435 -> 72459, /items/:id/reports 71733 -> 71756, /items/:id/attachments/:at 79111 -> 79136, /items/:id/attachments/:at+note 84169 -> 84199, /items/new 69898 -> 69916, /items/:id/edit 69898 -> 69916, /needs-you 49326 -> 49332, /projects 59036 -> 59047, /projects/:key 59036 -> 59047, /system 54265 -> 54275, /items/:id/assignments 72400 -> 72419.
 * docs/specs/2026-12-10-web-nav task 4 (P4 origin nav in router.ts and routes.ts, goBack, Shell mobile Back fallback via projectKey, all on the entry with no new module; desktop Back and Projects crumbs in Header.tsx and FormPage.tsx; coordinator ruling msg_7f857e2578d8): entry 42699 -> 42852, src/form/FormPage.tsx 26919 -> 26990, src/item/ItemPage.tsx 22569 -> 22671, src/needs/NeedsPage.tsx 6307 -> 6310, /board 43030 -> 43180, /items/:id 68412 -> 68674, /items/new 69618 -> 69842, /items/:id/edit 69618 -> 69842, /items/:id/threads 74409 -> 74677, /items/:id/threads+compose 79270 -> 79534, /items/:id+stage 73347 -> 73606, /items/:id/docs 71998 -> 72260, /items/:id/reports 71272 -> 71544, /items/:id/attachments/:at 78671 -> 78924, /items/:id/attachments/:at+note 83734 -> 83985, /needs-you 49006 -> 49162, /projects 58699 -> 58838, /projects/:key 58699 -> 58838, /system 53939 -> 54087, /items/:id/assignments 71951 -> 72220.
 * docs/specs/2026-12-10-web-nav task 4 review fix (navigate replace keeps the entry's px, R5.6; chunk-hash churn only): src/form/FormPage.tsx 26990 -> 26997, src/item/ItemPage.tsx 22671 -> 22672.
 * Merge of main (#128 P3 squash 95937b50, with its review fixes) into docs/specs/2026-12-10-web-nav P4 (caps were the max of both sides; moved caps set to the measured merged build, no new code; values versus main): src/form/FormPage.tsx 26933 -> 27014, src/item/ItemPage.tsx 22725 -> 22816, src/move/MoveTo.tsx 6662 -> 6642, src/move/dialogs.tsx 4026 -> 4015, src/attach/AttachmentsCard.tsx 3456 -> 3441, src/reports/ReportsTab.tsx 8329 -> 8291, src/item/stages.tsx 4948 -> 4940, src/item/approvals.tsx 3320 -> 3321, src/item/confirm.tsx 5031 -> 5014, src/needs/NeedsPage.tsx 6311 -> 6300, src/project/ProjectPage.tsx 16020 -> 16007, src/project/dialogs.tsx 3528 -> 3518, src/system/SystemPage.tsx 11293 -> 11244, src/assign/AssignTab.tsx 13451 -> 13424, /board 43358 -> 43507, /items/:id 68862 -> 69139, /items/:id/threads 74849 -> 75130, /items/:id/threads+compose 79706 -> 79987, /items/:id+stage 73806 -> 74079, /items/:id/docs 72459 -> 72737, /items/:id/reports 71756 -> 72006, /items/:id/attachments/:at 79136 -> 79397, /items/:id/attachments/:at+note 84199 -> 84459, /items/new 69916 -> 70192, /items/:id/edit 69916 -> 70192, /needs-you 49332 -> 49478, /projects 59047 -> 59185, /projects/:key 59047 -> 59185, /system 54275 -> 54422, /items/:id/assignments 72419 -> 72689, entry 43027 -> 43178.
 * docs/specs/2026-12-10-web-nav P4 #128 review comments (scroll restore clamped and stopped by user input, Discard after a guarded Back finishes it with history.back, legacy migration split to the lazy src/board/legacy.ts with a new cap of 388 at measured size; caps at measured size): src/item/ItemPage.tsx 22816 -> 22824, src/move/MoveTo.tsx 6642 -> 6643, src/attach/AttachmentsCard.tsx 3441 -> 3445, src/item/confirm.tsx 5014 -> 5018, src/needs/NeedsPage.tsx 6300 -> 6306, src/project/ProjectPage.tsx 16007 -> 16031, src/project/dialogs.tsx 3518 -> 3521, src/system/SystemPage.tsx 11244 -> 11255, src/assign/AssignTab.tsx 13424 -> 13428, /board 43507 -> 43535, /items/:id 69139 -> 69178, /items/:id/threads 75130 -> 75172, /items/:id/threads+compose 79987 -> 80033, /items/:id+stage 74079 -> 74108, /items/:id/docs 72737 -> 72766, /items/:id/reports 72006 -> 72030, /items/:id/attachments/:at 79397 -> 79439, /items/:id/attachments/:at+note 84459 -> 84495, /items/new 70192 -> 70219, /items/:id/edit 70192 -> 70219, /needs-you 49478 -> 49511, /projects 59185 -> 59236, /projects/:key 59185 -> 59236, /system 54422 -> 54460, /items/:id/assignments 72689 -> 72729, entry 43178 -> 43205.
 * docs/specs/2026-12-10-web-nav task 5 (P5 /settings route in routes.ts, avatar Settings item and active state in AvatarMenu.tsx, account menu in MobileHeader.tsx, all on the entry with no new module or preload path; SettingsPage shares the System chunk; coordinator msg_936ac3909b83; caps at measured size): src/form/FormPage.tsx 26990 -> 27025, src/item/ItemPage.tsx 22671 -> 22686, src/move/MoveTo.tsx 6651 -> 6655, src/move/dialogs.tsx 4014 -> 4025, src/annotate/NoteEditor.tsx 7644 -> 7647, src/item/approvals.tsx 3303 -> 3306, src/needs/NeedsPage.tsx 6310 -> 6318, src/project/ProjectPage.tsx 16000 -> 16004, src/project/dialogs.tsx 3512 -> 3513, src/project/History.tsx 901 -> 902, src/system/SystemPage.tsx 11284 -> 11406, src/assign/AssignTab.tsx 13443 -> 13457, /board 43180 -> 43247, /items/:id 68674 -> 68759, /items/:id/threads 74677 -> 74766, /items/:id/threads+compose 79534 -> 79624, /items/:id+stage 73606 -> 73700, /items/:id/docs 72260 -> 72352, /items/:id/reports 71544 -> 71627, /items/:id/attachments/:at 78924 -> 79019, /items/:id/attachments/:at+note 83985 -> 84087, /items/new 69842 -> 69942, /items/:id/edit 69842 -> 69942, /needs-you 49162 -> 49235, /projects 58838 -> 58921, /projects/:key 58838 -> 58921, /system 54087 -> 54323, /items/:id/assignments 72220 -> 72313, entry 42852 -> 42917, /settings new at 54323.
 * docs/specs/2026-12-10-web-nav task 5 rework 1 (SettingsPage skeleton gated on no read yet; chunk-hash churn, no new import; caps at measured size): src/form/FormPage.tsx 27025 -> 27027, src/item/ItemPage.tsx 22686 -> 22696, src/move/dialogs.tsx 4025 -> 4026, src/threads/ThreadsTab.tsx 12186 -> 12188, src/threads/Composer.tsx 7969 -> 7971, src/docs/DocsTab.tsx 9331 -> 9334, src/reports/ReportsTab.tsx 8308 -> 8312, src/item/approvals.tsx 3306 -> 3307, src/item/changes.tsx 3645 -> 3648, src/system/SystemPage.tsx 11406 -> 11409, src/assign/AssignTab.tsx 13457 -> 13459, /items/:id 68759 -> 68771, /items/:id/threads 74766 -> 74776, /items/:id/threads+compose 79624 -> 79636, /items/:id+stage 73700 -> 73711, /items/:id/docs 72352 -> 72364, /items/:id/reports 71627 -> 71638, /items/:id/attachments/:at 79019 -> 79030, /items/:id/attachments/:at+note 84087 -> 84095, /items/:id/assignments 72313 -> 72319.
 * Merge of main (#129 P4 squash 3fa5c22a, with its review fixes) into docs/specs/2026-12-10-web-nav P5 (caps were the max of both sides; moved caps set to the measured merged build, no new code; values versus the max): src/form/FormPage.tsx 27027 -> 27025, src/item/ItemPage.tsx 22824 -> 22834, src/move/MoveTo.tsx 6655 -> 6647, src/move/dialogs.tsx 4026 -> 4017, src/threads/ThreadsTab.tsx 12188 -> 12166, src/threads/Composer.tsx 7971 -> 7968, src/attach/AttachmentsCard.tsx 3459 -> 3449, src/docs/DocsTab.tsx 9334 -> 9325, src/reports/ReportsTab.tsx 8312 -> 8297, src/annotate/NoteEditor.tsx 7647 -> 7632, src/item/stages.tsx 4941 -> 4939, src/item/approvals.tsx 3321 -> 3306, src/item/confirm.tsx 5018 -> 5024, src/board/legacy.ts 388 -> 390, src/item/changes.tsx 3648 -> 3639, src/needs/NeedsPage.tsx 6318 -> 6306, src/project/ProjectPage.tsx 16031 -> 16039, src/project/dialogs.tsx 3521 -> 3526, src/project/History.tsx 902 -> 898, src/system/SystemPage.tsx 11409 -> 11414, src/assign/AssignTab.tsx 13459 -> 13432, /board 43535 -> 43594, /items/:id 69178 -> 69251, /items/:id/threads 75172 -> 75244, /items/:id/threads+compose 80033 -> 80107, /items/:id+stage 74108 -> 74190, /items/:id/docs 72766 -> 72848, /items/:id/reports 72030 -> 72116, /items/:id/attachments/:at 79439 -> 79518, /items/:id/attachments/:at+note 84495 -> 84575, /items/new 70219 -> 70289, /items/:id/edit 70219 -> 70289, /needs-you 49511 -> 49570, /projects 59236 -> 59303, /projects/:key 59236 -> 59303, /system 54460 -> 54678, /settings 54323 -> 54678, /items/:id/assignments 72729 -> 72799, entry 43205 -> 43264.
 * docs/specs/2026-12-10-web-nav P5 #129 review comments (scroll restore stops at the clamped target and on pointerdown, on the entry; the lazy legacy migration sets the board query only while still on /board; caps at measured size): src/form/FormPage.tsx 27025 -> 27041, src/item/ItemPage.tsx 22834 -> 22844, src/move/MoveTo.tsx 6647 -> 6649, src/move/dialogs.tsx 4017 -> 4019, src/threads/ThreadsTab.tsx 12166 -> 12168, src/threads/Composer.tsx 7968 -> 7963, src/attach/AttachmentsCard.tsx 3449 -> 3450, src/attach/upload.tsx 3221 -> 3128, src/docs/DocsTab.tsx 9325 -> 9322, src/reports/ReportsTab.tsx 8297 -> 8294, src/annotate/NoteEditor.tsx 7632 -> 7633, src/item/stages.tsx 4939 -> 4937, src/item/approvals.tsx 3306 -> 3307, src/board/legacy.ts 390 -> 389, src/item/changes.tsx 3639 -> 3640, src/needs/NeedsPage.tsx 6306 -> 6309, src/project/ProjectPage.tsx 16039 -> 16047, src/project/CharterEditor.tsx 7336 -> 7332, src/project/dialogs.tsx 3526 -> 3524, src/project/History.tsx 898 -> 900, src/assign/AssignTab.tsx 13432 -> 13442, /board 43594 -> 43609, /items/:id 69251 -> 69277, /items/:id/threads 75244 -> 75269, /items/:id/threads+compose 80107 -> 80128, /items/:id+stage 74190 -> 74214, /items/:id/docs 72848 -> 72869, /items/:id/reports 72116 -> 72137, /items/:id/attachments/:at 79518 -> 79541, /items/:id/attachments/:at+note 84575 -> 84598, /items/new 70289 -> 70320, /items/:id/edit 70289 -> 70320, /needs-you 49570 -> 49588, /projects 59303 -> 59326, /projects/:key 59303 -> 59326, /system 54678 -> 54693, /settings 54678 -> 54693, /items/:id/assignments 72799 -> 72829, entry 43264 -> 43279.
 * docs/specs/2026-12-10-web-nav P5 #130 review F1-F5 (scroll restore retries the saved target until reached, input or 5 s, on the entry; legacy filters stored as the last board query when the user left /board; Settings stale-check line; System skeleton title; caps at measured size): src/threads/Composer.tsx 7963 -> 7965, src/system/SystemPage.tsx 11414 -> 11427, /board 43609 -> 43613, /system 54693 -> 54711, /settings 54693 -> 54711, entry 43279 -> 43284.
 * docs/specs/2026-12-10-web-nav task 6 merge of origin/main #130 (P6 mobile item tabs History and Assignments in ItemPage.tsx on top of P1-P5 with review fixes; no new import, chunk-hash churn; larger cap of each side, raised to measured on the merged tree): src/threads/ThreadsTab.tsx 12168 -> 12170, src/threads/Composer.tsx 7965 -> 7966, src/docs/DocsTab.tsx 9322 -> 9324, src/annotate/NoteEditor.tsx 7633 -> 7634, src/item/approvals.tsx 3307 -> 3308, src/needs/NeedsPage.tsx 6309 -> 6313, src/project/ProjectPage.tsx 16047 -> 16054, src/project/CharterEditor.tsx 7332 -> 7333, src/project/dialogs.tsx 3524 -> 3528, src/system/SystemPage.tsx 11427 -> 11444, /board 43613 -> 43620, /items/:id/threads 75269 -> 75270, /items/:id/threads+compose 80128 -> 80131, /items/:id/docs 72869 -> 72870, /items/:id/attachments/:at 79541 -> 79546, /items/:id/attachments/:at+note 84598 -> 84605, /items/new 70320 -> 70327, /items/:id/edit 70320 -> 70327, /needs-you 49588 -> 49603, /projects 59326 -> 59344, /projects/:key 59326 -> 59344, /system 54711 -> 54734, /settings 54711 -> 54734, entry 43284 -> 43290.
 * docs/specs/2026-12-10-web-nav task 7 merge of origin/main #131 (P7 Details Project value Link in Details.tsx on top of P1-P6 with review fixes; no new import; caps were the larger of each side, moved caps set to the measured merged build; values versus main): src/move/MoveTo.tsx 6649 -> 6647, src/move/dialogs.tsx 4019 -> 4015, src/threads/ThreadsTab.tsx 12170 -> 12163, src/attach/AttachmentsCard.tsx 3450 -> 3445, src/attach/upload.tsx 3128 -> 3122, src/docs/DocsTab.tsx 9324 -> 9319, src/reports/ReportsTab.tsx 8294 -> 8290, src/annotate/NoteEditor.tsx 7634 -> 7633, src/item/stages.tsx 4937 -> 4932, src/item/approvals.tsx 3308 -> 3306, src/item/confirm.tsx 5024 -> 5018, src/item/changes.tsx 3640 -> 3639, src/needs/NeedsPage.tsx 6313 -> 6310, src/project/CharterEditor.tsx 7333 -> 7331, src/project/History.tsx 900 -> 898, src/assign/AssignTab.tsx 13442 -> 13430.
 * docs/specs/2026-12-10-web-nav task 7 #132 review F1 (Details Project link uses projectHref from text/labels.ts on the entry; one more import name, chunk-hash churn; caps at measured size): src/form/FormPage.tsx 27041 -> 27042, src/item/ItemPage.tsx 22844 -> 22854, src/move/MoveTo.tsx 6647 -> 6651, src/move/dialogs.tsx 4015 -> 4020, src/threads/ThreadsTab.tsx 12163 -> 12175, src/attach/AttachmentsCard.tsx 3445 -> 3449, src/attach/upload.tsx 3122 -> 3128, src/docs/DocsTab.tsx 9319 -> 9328, src/reports/ReportsTab.tsx 8290 -> 8297, src/annotate/NoteEditor.tsx 7633 -> 7638, src/item/approvals.tsx 3306 -> 3309, src/item/confirm.tsx 5018 -> 5028, src/board/legacy.ts 389 -> 390, src/item/changes.tsx 3639 -> 3642, src/needs/NeedsPage.tsx 6310 -> 6312, src/project/CharterEditor.tsx 7331 -> 7337, src/project/History.tsx 898 -> 899, src/assign/AssignTab.tsx 13430 -> 13446, /items/:id 69277 -> 69290, /items/:id/threads 75270 -> 75290, /items/:id/threads+compose 80131 -> 80150, /items/:id+stage 74214 -> 74222, /items/:id/docs 72870 -> 72889, /items/:id/reports 72137 -> 72154, /items/:id/attachments/:at 79546 -> 79554, /items/:id/attachments/:at+note 84605 -> 84616, /items/:id/assignments 72829 -> 72846.
 * fix(web) board Show more updater (setExpanded takes the updater form in BoardPage.tsx; no new import, chunk-hash churn; caps at measured size): src/item/stages.tsx 4932 -> 4933, /items/:id 69290 -> 69291, /items/:id+stage 74222 -> 74224, /items/:id/attachments/:at 79554 -> 79559, /items/:id/assignments 72846 -> 72848.
 * docs/specs/2026-12-10-listen-addresses task 1 (entry +9 B: "change network access" action text and the listen rule case in text/rules.ts; the rest is chunk-hash churn; coordinator ruling msg_8d4f70cc57e6): entry 43290 -> 43299, src/item/ItemPage.tsx 22854 -> 22862, src/move/MoveTo.tsx 6651 -> 6652, src/move/dialogs.tsx 4020 -> 4021, src/threads/Composer.tsx 7966 -> 7971, src/attach/AttachmentsCard.tsx 3449 -> 3454, src/attach/upload.tsx 3128 -> 3131, src/docs/DocsTab.tsx 9328 -> 9332, src/item/stages.tsx 4933 -> 4940, src/item/changes.tsx 3642 -> 3643, src/needs/NeedsPage.tsx 6312 -> 6314, src/project/CharterEditor.tsx 7337 -> 7338, /board 43620 -> 43629, /items/:id 69291 -> 69319, /items/:id/threads 75290 -> 75314, /items/:id/threads+compose 80150 -> 80178, /items/:id+stage 74224 -> 74259, /items/:id/docs 72889 -> 72917, /items/:id/reports 72154 -> 72177, /items/:id/attachments/:at 79559 -> 79587, /items/:id/attachments/:at+note 84616 -> 84648, /items/new 70327 -> 70340, /items/:id/edit 70327 -> 70340, /needs-you 49603 -> 49613, /projects 59344 -> 59352, /projects/:key 59344 -> 59352, /system 54734 -> 54740, /settings 54734 -> 54740, /items/:id/assignments 72848 -> 72869.
 * docs/specs/2026-12-10-listen-addresses task 5 (Network access card in system/Network.tsx, Qr.tsx, net.ts and client/listen.ts in the System chunk, Listening on list on SystemPage; entry +13 B: the /system and /settings preload lists gain the Select chunk, the rest is chunk-hash churn, no new static import; coordinator rulings msg_3b28ab1589de and msg_04a0a905398e; caps at measured size): src/form/FormPage.tsx 27042 -> 27056, src/item/ItemPage.tsx 22862 -> 22870, src/move/MoveTo.tsx 6652 -> 6657, src/move/dialogs.tsx 4021 -> 4026, src/threads/ThreadsTab.tsx 12175 -> 12179, src/attach/AttachmentsCard.tsx 3454 -> 3456, src/attach/upload.tsx 3131 -> 3135, src/reports/ReportsTab.tsx 8297 -> 8302, src/annotate/NoteEditor.tsx 7638 -> 7639, src/item/confirm.tsx 5028 -> 5035, src/board/legacy.ts 390 -> 391, src/item/changes.tsx 3643 -> 3646, src/needs/NeedsPage.tsx 6314 -> 6319, src/project/ProjectPage.tsx 16054 -> 16056, src/project/dialogs.tsx 3528 -> 3532, src/project/History.tsx 899 -> 901, src/system/SystemPage.tsx 11444 -> 14321, src/assign/AssignTab.tsx 13446 -> 13455, /board 43629 -> 43643, /items/:id 69319 -> 69342, /items/:id/threads 75314 -> 75338, /items/:id/threads+compose 80178 -> 80201, /items/:id+stage 74259 -> 74277, /items/:id/docs 72917 -> 72936, /items/:id/reports 72177 -> 72203, /items/:id/attachments/:at 79587 -> 79612, /items/:id/attachments/:at+note 84648 -> 84674, /items/new 70340 -> 70368, /items/:id/edit 70340 -> 70368, /needs-you 49613 -> 49631, /projects 59352 -> 59368, /projects/:key 59352 -> 59368, /system 54740 -> 57633, /settings 54740 -> 57633, /items/:id/assignments 72869 -> 72895, entry 43299 -> 43312.
 * docs/specs/2026-12-10-listen-addresses task 5 rework 1 (Network.tsx clears the read alert on a good read; chunk-hash churn only, no new import; coordinator ruling msg_f02d7763c480): entry 43312 -> 43318, /board 43643 -> 43647.
 * docs/specs/2026-12-10-listen-addresses RL15 web (net.ts tailscaleCandidate replaces the range test, SystemPage chunk -207 B; the rest is chunk-hash churn from the entry hash, no new import; caps at measured size): src/move/dialogs.tsx 4026 -> 4027, src/item/approvals.tsx 3309 -> 3310, src/board/legacy.ts 391 -> 392, src/project/ProjectPage.tsx 16056 -> 16058, src/project/dialogs.tsx 3532 -> 3534.
 * docs/specs/2026-12-10-listen-addresses task 6 (merge of main #136-#138, then the insecure-context fix: client/key.ts newKey replaces crypto.randomUUID, on the entry via client/http.ts; clipboard guards; #138 review F1-F4 in Network.tsx and net.ts; coordinator ruling msg_f4a18b6b8eb2; caps at measured size): entry 43318 -> 43376, src/move/MoveTo.tsx 6657 -> 6661, src/item/approvals.tsx 3310 -> 3311, /board 43647 -> 43706, /items/:id 69342 -> 69390, /items/:id/threads 75338 -> 75351, /items/:id+stage 74277 -> 74323, /items/:id/docs 72936 -> 72984, /items/:id/reports 72203 -> 72244, /items/:id/attachments/:at 79612 -> 79662, /items/:id/attachments/:at+note 84674 -> 84711, /items/new 70368 -> 70416, /items/:id/edit 70368 -> 70416, /needs-you 49631 -> 49675, /projects 59368 -> 59422, /projects/:key 59368 -> 59422, /items/:id/assignments 72895 -> 72944.
 * docs/specs/2026-12-10-listen-addresses task 6 verifier fixes (Network.tsx pair-link expiry timer kept in a ref and cleared on unmount and on a new link; pair reply sets the panel only if it is still that row's; in the System chunk, the rest is chunk-hash churn; coordinator ruling msg_87867141c6b0; caps at measured size): entry 43376 -> 43381, /board 43706 -> 43712, /items/:id 69390 -> 69400, /items/:id/threads 75351 -> 75365, /items/:id/threads+compose 80201 -> 80211, /items/:id+stage 74323 -> 74335, /items/:id/docs 72984 -> 72990, /items/:id/reports 72244 -> 72256, /items/:id/attachments/:at 79662 -> 79671, /items/:id/attachments/:at+note 84711 -> 84724, /needs-you 49675 -> 49679, /projects 59422 -> 59432, /projects/:key 59422 -> 59432, /system 57633 -> 57672, /settings 57633 -> 57672, /items/:id/assignments 72944 -> 72958.
 * docs/specs/2026-12-10-listen-addresses #140 review F1/F2 (Network.tsx ignores a stale pair reply, in the System chunk; RequestBar Copy uses ui/copy.ts copyWithTip, chunk-hash churn in shared chunks; no entry raise; caps at measured size): src/item/approvals.tsx 3311 -> 3314, src/item/changes.tsx 3646 -> 3647, /system 57672 -> 57689, /settings 57672 -> 57689.
 * PR #148 Draft go text (the "proposal" reason in text/flags.ts is shorter; gzip and chunk-hash churn, no new import; caps at measured size; foreman ruling msg_58a7f6d7ed25): entry 43381 -> 43385, /board 43712 -> 43714.
 * Cards per column (7 by default, a Settings card; the board reads the stored value): entry 43385 -> 43411, /board 43714 -> 43740, /items/new and /items/:id/edit 70416 -> 70459, /needs-you 49679 -> 49694, /projects and /projects/:key 59432 -> 59441, /system and /settings 57689 -> 58137; system/SystemPage.tsx 14321 -> 14726.
 * PR 152 review round 1 F1 (the card follows the board value; NumberSetting comments restored, valueOf removed; caps at measured size): entry 43411 -> 43419, /board 43740 -> 43748, /items/:id 69400 -> 69415, /items/:id/threads 75365 -> 75379, /items/:id/threads+compose 80211 -> 80225, /items/:id+stage 74335 -> 74348, /items/:id/docs 72990 -> 73006, /items/:id/reports 72256 -> 72266, /items/new and /items/:id/edit 70459 -> 70478, /needs-you 49694 -> 49698, /projects and /projects/:key 59441 -> 59458, /items/:id/assignments 72958 -> 72969; form/FormPage.tsx 27056 -> 27059.
 * System page Log in action (system/RepoState.tsx and client/login.ts in the System chunk; system/poll.ts reads again when a refresh is asked for during a read; no new static import or preload path on the entry, no entry raise; foreman ruling msg_713b369213f7; caps at measured size): src/system/SystemPage.tsx 14321 -> 15077, /system 57689 -> 58461, /settings 57689 -> 58461.
 * System page Log in action, review round 1 (system/RepoState.tsx keeps the accounts as the dialog opened and clears the sent login; system/poll.ts drops a read that a refresh overtook; no new import, no entry raise; foreman ruling msg_713b369213f7; caps at measured size): src/system/SystemPage.tsx 15077 -> 15182, /system 58461 -> 58564, /settings 58461 -> 58564.
 * System page Log in action, review round 2 (system/poll.ts drops a read only for a login, not for Retry; system/RepoState.tsx forgets a failed login once the repo has a login; no new import, no entry raise; foreman ruling msg_713b369213f7; caps at measured size): src/system/SystemPage.tsx 15182 -> 15201, /system 58564 -> 58581, /settings 58564 -> 58581.
 * System page Log in action, merge of main #150 (both sides' System chunk changes together; no new import, no entry raise, entry 43398 under main's 43401; foreman ruling msg_828ed9bb7459; main's cap to the size measured on the merged build): src/system/SystemPage.tsx 14382 -> 15269, /system 57783 -> 58667, /settings 57783 -> 58667.
 * PR 152 cards per column, merge of main #150, #151 and #154 (both sides' changes together, plus the dialog text for 1 card; no new import; main's cap to the size measured on the merged build): entry 43401 -> 43445, src/form/FormPage.tsx 27252 -> 27271, src/system/SystemPage.tsx 15269 -> 15686, /board 43731 -> 43776, /items/:id 70354 -> 70372, /items/:id/threads 76328 -> 76344, /items/:id/threads+compose 81173 -> 81188, /items/:id+stage 75288 -> 75303, /items/:id/docs 73942 -> 73958, /items/:id/reports 73233 -> 73250, /items/:id/attachments/:at 80561 -> 80579, /items/:id/attachments/:at+note 85610 -> 85626, /items/new 70653 -> 70716, /items/:id/edit 70653 -> 70716, /needs-you 49796 -> 49833, /projects 59522 -> 59547, /projects/:key 59522 -> 59547, /system 58667 -> 59131, /settings 58667 -> 59131, /items/:id/assignments 74119 -> 74128.
 * it_9bb2e7d601 (popup placement on the entry, lazy swipe and mermaid; caps at measured size): entry 43445 -> 43832; every other raise is in that commit's diff.
 * it_572b2bb6ac (Replaced items: a Replaced chip on the board card brings StatusChip and status.css into the entry; the Replaced notice and its link; the merge of main fc1d11b with #147, #150-#154; foreman ruling msg_320b935bcb70, measured on the merged tree): entry 43832 -> 43991; routes /board 44162 -> 44323, /system 59510 -> 59728, /settings 59510 -> 59728 (the entry plus SystemPage.tsx); groups src/move/MoveTo.tsx 6680 -> 6683, src/move/dialogs.tsx 4023 -> 4026, src/threads/ThreadsTab.tsx 12306 -> 12349, src/threads/Composer.tsx 8201 -> 8205, src/attach/AttachmentsCard.tsx 3496 -> 3506, src/attach/upload.tsx 3192 -> 3199, src/docs/DocsTab.tsx 9569 -> 9582, src/reports/ReportsTab.tsx 8498 -> 8513, src/annotate/AnnotateView.tsx 16938 -> 16949, src/annotate/NoteEditor.tsx 7901 -> 7904, src/item/stages.tsx 4938 -> 4945, src/item/approvals.tsx 3382 -> 3394, src/item/confirm.tsx 5102 -> 5107, src/item/ConfirmDialog.tsx 1737 -> 1738, src/board/search.ts 330 -> 332, src/board/legacy.ts 389 -> 391, src/item/changes.tsx 3839 -> 3843, src/project/CharterEditor.tsx 7596 -> 7601, src/project/dialogs.tsx 3590 -> 3592, src/project/History.tsx 898 -> 902, src/system/SystemPage.tsx 15678 -> 15737, src/assign/AssignTab.tsx 13986 -> 13996.
 * PR 159 rework 4 (Cancel request next to any notice while a start request is pending, no new import): item/ItemPage.tsx 23629 -> 23661, /items/:id 70739 -> 70771, /items/:id/threads 76652 -> 76688, /items/:id/threads+compose 81477 -> 81509, /items/:id+stage 75681 -> 75713, /items/:id/docs 74330 -> 74371, /items/:id/reports 73645 -> 73679, /items/:id/attachments/:at 80933 -> 80974, /items/:id/attachments/:at+note 85985 -> 86025, /items/:id/assignments 74478 -> 74512.
 */
export const ROUTE_CAPS = {
  "/board": 44320,
  "/items/:id": 70892,
  "/items/new": 71171,
  "/items/:id/edit": 71171,
  "/items/:id/threads": 76806,
  "/items/:id/threads+compose": 81630,
  "/items/:id+stage": 75830,
  "/items/:id/docs": 74478,
  "/items/:id/reports": 73793,
  "/items/:id/attachments/:at": 81087,
  "/items/:id/attachments/:at+note": 86137,
  "/needs-you": 50226,
  "/projects": 60135,
  "/projects/:key": 60135,
  "/system": 59743,
  "/items/:id/assignments": 74627,
  "/settings": 59743,
};
// docs/specs/2026-11-28-auto-merge-default review fix r2 (G1, G6 form code): FormPage.tsx 23645 -> 23704.
// docs/specs/2026-11-28-auto-merge-default review fix r2 (chunk-hash churn): AssignTab.tsx 9490 -> 9492.
// docs/specs/2026-11-28-project-store task 2 (chunk-hash churn): FormPage.tsx 23704 -> 23709, AssignTab.tsx 9492 -> 9496.
// docs/specs/2026-11-29-footprint-soak task 6 (footprint footer): SystemPage.tsx 10243 -> 11030; hash churn only: ProjectPage.tsx 12744 -> 12751, CharterEditor.tsx 5209 -> 5212, confirm.tsx 4998 -> 5002.
// docs/specs/2026-11-30-windows-green (Limit.tsx mount fix, chunk-hash churn): confirm.tsx 5002 -> 5008, ProjectPage.tsx 12751 -> 12756, /project 53827 -> 53833.
// status-display-bugs (system/model.ts texts): ProjectPage.tsx 12756 -> 12874, SystemPage.tsx 11030 -> 11152.
// status-display-bugs review fix (system/model.ts texts; the rest is chunk-hash churn): FormPage.tsx 24168 -> 24191, ItemPage.tsx 17461 -> 17473, confirm.tsx 5008 -> 5009, ProjectPage.tsx 12874 -> 13004, CharterEditor.tsx 5212 -> 5215, SystemPage.tsx 11152 -> 11275.
// PR 77 merge of main (chunk-hash churn): ItemPage.tsx 17473 -> 17475, SystemPage.tsx 11275 -> 11284, AssignTab.tsx 9615 -> 9616.
// fix-web-e2e (E12 doc typography in item.css, E13 Attachments version history): ItemPage.tsx 17473 -> 17565, AttachmentsCard.tsx 3056 -> 3437.
// fix-web-e2e merge of main #76 (One-Off coordinator texts in Details.tsx, AutoMergeDefault.tsx and shared modules): ItemPage.tsx 17565 -> 17568, AttachmentsCard.tsx 3437 -> 3447.
// fix-web-e2e merge of main #77 (v0.0.4 e2e texts on main plus this PR's E12 item.css and E13 version history; measured on the merged tree): ItemPage.tsx 17475 -> 17551, AttachmentsCard.tsx 3056 -> 3444.
// v0.0.6 e2e round 2 (R2-4 flag text in text/flags.ts; AttachmentsCard is chunk-hash churn): ItemPage.tsx 17551 -> 17581, AttachmentsCard.tsx 3444 -> 3446.
// docs/specs/2026-12-06-p119-types-cases task 17 (foreman msg_066f6beef35e; PR merge card, merge texts): ItemPage.tsx 17551 -> 17647, stages.tsx 4677 -> 4718.
// Merge of origin/main (v0.0.6 e2e round 2, R2-4 flag text): measured under the task 17 caps; AttachmentsCard.tsx 3444 -> 3446 (chunk-hash churn, main's value).
// docs/specs/2026-12-06-p119-types-cases P3 merge of origin/main #82 (merge confirm copy; chunk-hash churn, measured on the merged tree): ItemPage.tsx 17647 -> 17652, NeedsPage.tsx 6290 -> 6291.
// docs/specs/2026-12-06-p119-types-cases task 6 (Task/Spike labels and rule texts on the entry; QA radio and Spike Accept bring Radio, TextField and controls.css into the item route; coordinator OK O1): FormPage.tsx 24191 -> 24494, ItemPage.tsx 17551 -> 20278, AssignTab.tsx 9616 -> 10895.
// P119 P1 task 8 merge of main #81 (chunk-hash churn, no new imports; coordinator ruling msg_da9c5c6f73eb O1, 2026-12-06): FormPage.tsx 24494 -> 24506, AttachmentsCard.tsx 3446 -> 3448, NeedsPage.tsx 6290 -> 6296.
// P119 P1 merge of main #84 and #86 (foreman ruling msg_8b9808f79e1c, 2026-12-06): FormPage.tsx 24506 -> 24510, ItemPage.tsx 20308 -> 20378, NeedsPage.tsx 6296 -> 6298.
// docs/specs/2026-12-06-p110-web-ui P1 CI fix (chunk-hash churn, pre-approved raise): CharterEditor.tsx 5215 -> 5216.
// Cards per column (Settings card and board cap, measured on the merged tree): system/SystemPage.tsx 14321 -> 14726.
// fix/waiting-item-actions review round 1 (F2 sentence and F3 need line, chunk-hash churn; caps at measured size, entry under budget at 43392): item/ItemPage.tsx 23735 -> 23739, move/MoveTo.tsx 6661 -> 6663, assign/AssignTab.tsx 13862 -> 13868, /items/:id/threads 76257 -> 76258, /items/:id/docs 73880 -> 73881, /items/new and /items/:id/edit 70429 -> 70434, /system and /settings 57703 -> 57704.
// fix/waiting-item-actions (Choose agent, Move to on Drafts, item page waiting sentences; merge of origin/main #148 and #149; measured on the merged build):entry 43385 -> 43400, item/ItemPage.tsx 22870 -> 23735, assign/AssignTab.tsx 13455 -> 13862, route /board 43714 -> 43730, /items/:id 69400 -> 70293, /items/:id/threads 75365 -> 76257, /items/:id/threads+compose 80211 -> 81108, /items/:id+stage 74335 -> 75227, /items/:id/docs 72990 -> 73880, /items/:id/reports 72256 -> 73143, /items/:id/attachments/:at 79671 -> 80518, /items/:id/attachments/:at+note 84724 -> 85570, /items/new and /items/:id/edit 70416 -> 70429, /needs-you 49679 -> 49711, /projects and /projects/:key 59432 -> 59446, /system and /settings 57689 -> 57703, /items/:id/assignments 72958 -> 73849.
// fix/waiting-item-actions TC1 and L2/L3 (Choose agent lands on the Agent field; a closed item of this login says nothing about another login; resolving actions first in the header; readOnlyText and offReason shared, chunk churn, no new static import on the entry; caps at measured size, entry 43388 under the unchanged budget): form/FormPage.tsx 27056 -> 27165, item/ItemPage.tsx 23739 -> 23803, threads/ThreadsTab.tsx 12179 -> 12184, threads/Composer.tsx 7971 -> 8023, attach/AttachmentsCard.tsx 3456 -> 3489, attach/upload.tsx 3135 -> 3176, docs/DocsTab.tsx 9332 -> 9353, annotate/NoteEditor.tsx 7639 -> 7696, item/approvals.tsx 3314 -> 3376, item/confirm.tsx 5035 -> 5077, needs/NeedsPage.tsx 6319 -> 6386, project/ProjectPage.tsx 16058 -> 16102, project/CharterEditor.tsx 7338 -> 7393, project/dialogs.tsx 3534 -> 3576, system/SystemPage.tsx 14321 -> 14360, assign/AssignTab.tsx 13868 -> 14055; route /board 43730 -> 43716, /items/:id 70293 -> 70309, /items/:id/threads 76258 -> 76282, /items/:id/threads+compose 81108 -> 81127, /items/:id+stage 75227 -> 75240, /items/:id/docs 73881 -> 73894, /items/:id/reports 73143 -> 73191, /items/:id/attachments/:at 80518 -> 80514, /items/:id/attachments/:at+note 85570 -> 85560, /items/new and /items/:id/edit 70434 -> 70553, /needs-you 49711 -> 49774, /projects and /projects/:key 59446 -> 59490, /system and /settings 57704 -> 57748, /items/:id/assignments 73849 -> 74023.
// fix/waiting-item-actions review F1 (a late agent list no longer takes focus from a field the user is typing in; lazy chunk hash and size churn from the Pickers.tsx effect; measured on the fixed tree): entry 43400 -> 43401, src/form/FormPage.tsx 27165 -> 27252, src/item/ItemPage.tsx 23803 -> 23824, src/threads/ThreadsTab.tsx 12184 -> 12201, src/threads/Composer.tsx 8023 -> 8027, src/attach/AttachmentsCard.tsx 3489 -> 3500, src/attach/upload.tsx 3176 -> 3188, src/docs/DocsTab.tsx 9353 -> 9369, src/annotate/NoteEditor.tsx 7696 -> 7701, src/item/approvals.tsx 3376 -> 3379, src/item/confirm.tsx 5077 -> 5100, src/needs/NeedsPage.tsx 6386 -> 6395, src/project/ProjectPage.tsx 16102 -> 16121, src/project/CharterEditor.tsx 7393 -> 7395, src/project/dialogs.tsx 3576 -> 3592, src/system/SystemPage.tsx 14360 -> 14382, src/assign/AssignTab.tsx 14055 -> 14128, /board 43716 -> 43731, /items/:id 70309 -> 70354, /items/:id/threads 76282 -> 76328, /items/:id/threads+compose 81127 -> 81173, /items/:id+stage 75240 -> 75288, /items/:id/docs 73894 -> 73942, /items/:id/reports 73191 -> 73233, /items/:id/attachments/:at 80514 -> 80561, /items/:id/attachments/:at+note 85560 -> 85610, /items/new 70553 -> 70653, /items/:id/edit 70553 -> 70653, /needs-you 49774 -> 49796, /projects 59490 -> 59522, /projects/:key 59490 -> 59522, /system 57748 -> 57783, /settings 57748 -> 57783, /items/:id/assignments 74023 -> 74119.
// item-details-type-row (Type row in Details, no new imports; chunk-hash and size churn; caps at measured size on origin/main 6bff631a): entry 43991 -> 43997, route /board 44323 -> 44327.
// it_b7fcec52dc (Needs you Repo column: 4.5em name cap, merge of origin/main #156; caps at measured size on origin/main b9c118d, foreman msg_465041b2ee14): entry 43997 -> 44000, route /board 44327 -> 44330, src/annotate/NoteEditor.tsx 7904 -> 7906.
// it_dd45ee26dc (say why a repo is unavailable: still-opening text in project/text.ts, no new import; foreman approved msg_72bfc40f2cc1): entry 43991 -> 43998, /board 44323 -> 44328.
// it_dd45ee26dc rework 2 (unreadable reason left out of the copied report, store texts and login step, folder-not-git ranked last; chunk and size churn, within the 20 B allowance): entry 43997 -> 44001, route /board 44327 -> 44331, /system and /settings 59728 -> 59746, src/move/MoveTo.tsx 6683 -> 6686, src/move/dialogs.tsx 4026 -> 4029, src/system/SystemPage.tsx 15737 -> 15745.
// it_dd45ee26dc merge of origin/main 7761aebd (#155, #157; chunk and size churn, no new import; caps at measured size on the merged tree, growth against main within the foreman's 20 B allowance): entry 44000 -> 43992, route /board 44330 -> 44323, /system and /settings 59728 -> 59747, src/move/MoveTo.tsx 6683 -> 6684, src/move/dialogs.tsx 4026 -> 4027, src/reports/ReportsTab.tsx 8513 -> 8514, src/item/approvals.tsx 3394 -> 3395, src/board/legacy.ts 391 -> 392, src/project/dialogs.tsx 3592 -> 3593, src/system/SystemPage.tsx 15737 -> 15755, src/assign/AssignTab.tsx 13996 -> 13997.
// fix/override-button-reasons (a sentence for every flag reason, Request restart for a failed, lost or silent run, Open System; no new static import on the entry, which shrinks 43997 -> 43993 under the unchanged budget; caps at measured size): /items/:id 70507 -> 70511, /items/:id/threads 76391 -> 76426, /items/:id/threads+compose 81212 -> 81252, /items/:id+stage 75445 -> 75451, /items/:id/reports 73400 -> 73410, /items/:id/assignments 74278 -> 74283, src/board/legacy.ts 391 -> 392.
// fix/override-button-reasons rework (Drop assignment and its sentence in Code Review, QA and PR, the count in the header limit sentence; no new import, no entry raise; coordinator ruling msg_f35c2a67640c; caps at measured size): /items/:id 70511 -> 70615, /items/:id/threads 76426 -> 76531, /items/:id/threads+compose 81252 -> 81349, /items/:id+stage 75451 -> 75555, /items/:id/docs 74100 -> 74205, /items/:id/reports 73410 -> 73522, /items/:id/attachments/:at 80710 -> 80809, /items/:id/attachments/:at+note 85760 -> 85858, /items/:id/assignments 74283 -> 74356.
// fix/override-button-reasons merge of origin/main 7761aebd (#155, #157; no raise, entry 43995 under main's budget 44000; this item's caps lowered to the measured size of the merged build): /items/:id 70615 -> 70596, /items/:id/threads 76531 -> 76509, /items/:id/threads+compose 81349 -> 81331, /items/:id+stage 75555 -> 75536, /items/:id/docs 74205 -> 74185, /items/:id/reports 73522 -> 73500, /items/:id/attachments/:at 80809 -> 80790, /items/:id/attachments/:at+note 85858 -> 85836, /items/:id/assignments 74356 -> 74335, src/board/legacy.ts 392 -> 391 (main's cap, measured 388).
// fix/override-button-reasons rework 2 (sentences and actions true after a merge, outside In Progress, with a skipped stage and on a read-only item; no new import, one dropped; entry 43995 -> 43986; caps at measured size): /items/:id 70596 -> 70637, /items/:id/threads 76509 -> 76550, /items/:id/threads+compose 81331 -> 81371, /items/:id+stage 75536 -> 75576, /items/:id/docs 74185 -> 74229, /items/:id/reports 73500 -> 73542, /items/:id/attachments/:at 80790 -> 80833, /items/:id/attachments/:at+note 85836 -> 85884, /items/:id/assignments 74335 -> 74374.
// fix/override-button-reasons rework 3 (limits read from the item's own holds and tasks, the refusal as Start's tooltip, a sentence for a Spike report outside In Progress; no new import; entry stays 43986; caps at measured size): /items/:id 70637 -> 70739, /items/:id/threads 76550 -> 76652, /items/:id/threads+compose 81371 -> 81477, /items/:id+stage 75576 -> 75681, /items/:id/docs 74229 -> 74330, /items/:id/reports 73542 -> 73645, /items/:id/attachments/:at 80833 -> 80933, /items/:id/attachments/:at+note 85884 -> 85985, /items/:id/assignments 74374 -> 74478, src/item/ItemPage.tsx 23550 -> 23629.
// it_dd45ee26dc merge of origin/main 77f60b65 (#159, #160; no new import; growth likely from hash and compression changes, not confirmed; caps at measured size on the merged tree, from main's caps; foreman approved msg_a178f0000657): src/item/ItemPage.tsx 23661 -> 23686, src/move/MoveTo.tsx 6683 -> 6684, src/threads/Composer.tsx 8205 -> 8206, src/docs/DocsTab.tsx 9582 -> 9583, src/reports/ReportsTab.tsx 8513 -> 8522, src/annotate/AnnotateView.tsx 16949 -> 16951, src/item/stages.tsx 4945 -> 4949, src/item/approvals.tsx 3394 -> 3395, src/board/legacy.ts 391 -> 392, src/item/changes.tsx 3843 -> 3844, src/project/CharterEditor.tsx 7601 -> 7603, src/system/SystemPage.tsx 15737 -> 15754, /board 44330 -> 44320, /items/:id 70771 -> 70808, /items/:id/threads 76688 -> 76727, /items/:id/threads+compose 81509 -> 81552, /items/:id+stage 75713 -> 75757, /items/:id/docs 74371 -> 74408, /items/:id/reports 73679 -> 73718, /items/:id/attachments/:at 80974 -> 81014, /items/:id/attachments/:at+note 86025 -> 86068, /system 59728 -> 59743, /settings 59728 -> 59743, /items/:id/assignments 74512 -> 74551, entry 44000 -> 43989.
// it_cf3070abd2 (flag text of `ci-stalled` in text/flags.ts; no new import; caps at measured size, foreman ruling msg_1b4ba82a8a17): src/item/ItemPage.tsx 23686 -> 23727, src/move/dialogs.tsx 4026 -> 4028, /items/:id 70808 -> 70843, /items/:id/threads 76727 -> 76759, /items/:id/threads+compose 81552 -> 81579, /items/:id+stage 75757 -> 75788, /items/:id/docs 74408 -> 74438, /items/:id/reports 73718 -> 73748, /items/:id/attachments/:at 81014 -> 81042, /items/:id/attachments/:at+note 86068 -> 86091, /items/:id/assignments 74551 -> 74580.
// it_fe39ededca (flag text of `agent-unreachable` in text/flags.ts; no new import; caps at measured size, foreman ruling msg_c6e6314f8058): src/item/ItemPage.tsx 23727 -> 23784, /items/:id 70843 -> 70892, /items/:id/threads 76759 -> 76806, /items/:id/threads+compose 81579 -> 81630, /items/:id+stage 75788 -> 75830, /items/:id/docs 74438 -> 74478, /items/:id/reports 73748 -> 73793, /items/:id/attachments/:at 81042 -> 81087, /items/:id/attachments/:at+note 86091 -> 86137, /items/:id/assignments 74580 -> 74627.
export const CAPS = {
  // fix-qa-card (Task QA row without Undeclared, sr-only Radio legend, one-line Approvals triggers; no new imports; the rest is chunk-hash churn; foreman approved exact measured raises): src/form/FormPage.tsx 26864 -> 26884, src/item/ItemPage.tsx 22525 -> 22678, src/move/dialogs.tsx 4014 -> 4015, src/threads/ThreadsTab.tsx 12164 -> 12166, src/threads/Composer.tsx 7962 -> 7969, src/reports/ReportsTab.tsx 8308 -> 8310, src/item/stages.tsx 4937 -> 4939, src/item/approvals.tsx 3303 -> 3314, src/item/confirm.tsx 5009 -> 5018, src/project/dialogs.tsx 3512 -> 3525, src/system/SystemPage.tsx 11284 -> 11293.
  // e2e round 8 R8-1 (QaPhase "skipped" and its "Skipped" phase text in text/review.ts, chunk-hash churn; no new imports): form/FormPage.tsx 26855 -> 26864, docs/DocsTab.tsx 9319 -> 9330, reports/ReportsTab.tsx 8300 -> 8308, annotate/AnnotateView.tsx 16770 -> 16776, annotate/NoteEditor.tsx 7638 -> 7644, item/changes.tsx 3637 -> 3645, needs/NeedsPage.tsx 6306 -> 6307, project/ProjectPage.tsx 15552 -> 15558, project/CharterEditor.tsx 7331 -> 7334, assign/AssignTab.tsx 13433 -> 13441; routes /items/:id/threads 73185 -> 73186, /items/:id+stage 72338 -> 72339, /items/:id/docs 70992 -> 71004, /items/:id/reports 70269 -> 70278, /items/:id/attachments/:at 77685 -> 77690, /items/:id/attachments/:at+note 82747 -> 82757, /items/new 68579 -> 68598, /items/:id/edit 68579 -> 68598, /needs-you 48030 -> 48041, /project 57276 -> 57292, /system 53004 -> 53011, /items/:id/assignments 70950 -> 70961.
  // docs/specs/2026-12-06-p110-web-ui P5 (terminal focus links) (TermLink and Who on handles, MarkdownHtml handle upgrade; entry: lazy-preload map and chunk-hash churn, no new static import; foreman pre-approved raise, coordinator msg_24b3e0485ce7): form/FormPage.tsx 24731 -> 25988, item/ItemPage.tsx 20475 -> 21878, annotate/AnnotateView.tsx 15157 -> 15901, item/changes.tsx 2148 -> 2787, needs/NeedsPage.tsx 6300 -> 6304, project/ProjectPage.tsx 14023 -> 14691, project/CharterEditor.tsx 5215 -> 6480, project/History.tsx 891 -> 896, assign/AssignTab.tsx 11914 -> 12583.
  // docs/specs/2026-12-06-p110-web-ui P2 (markdown stylesheet) merge of main #95 and #101 (v0.0.9) on top of P2; no new imports; foreman pre-approved raise: form/FormPage.tsx 24736 -> 25870, item/ItemPage.tsx 20476 -> 21354, move/MoveTo.tsx 6648 -> 6651, move/dialogs.tsx 4013 -> 4014, project/ProjectPage.tsx 14025 -> 15168, project/CharterEditor.tsx 5215 -> 6342.
  // docs/specs/2026-12-06-p110-web-ui P2 (markdown stylesheet) merge of main #96 (P1 board height and note "+" on top of P2; no new imports; foreman pre-approved raise): form/FormPage.tsx 24731 -> 25847, item/ItemPage.tsx 20475 -> 21347, project/ProjectPage.tsx 15153 -> 15166.
  // docs/specs/2026-12-06-p110-web-ui P2 (markdown stylesheet) (markdown.css chunk adds one preload path to the entry, MarkdownHtml table scroll wrapper; merge of main #98 P4; coordinator ruling msg_435b3e857ed8, foreman pre-approval): form/FormPage.tsx 24731 -> 25841, item/ItemPage.tsx 20475 -> 21334, reports/ReportsTab.tsx 7792 -> 8093, project/ProjectPage.tsx 14023 -> 15153, project/CharterEditor.tsx 5215 -> 6344.
  // docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): item/ItemPage.tsx 20467 -> 20475.
  // docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): item/changes.tsx 2075 -> 2148.
  // docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): project/ProjectPage.tsx 13968 -> 14023.
  // docs/specs/2026-12-06-p110-web-ui P4 review rework (copy live region, stale-result guard, tip clamp, case-path rule): assign/AssignTab.tsx 11847 -> 11914.
  // docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): item/ItemPage.tsx 20437 -> 20467.
  // docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): item/changes.tsx 1228 -> 2075.
  // docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): project/ProjectPage.tsx 13005 -> 13968.
  // docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip): assign/AssignTab.tsx 10895 -> 11847.
  // docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): item/ItemPage.tsx 20475 -> 20499.
  // docs/specs/2026-12-06-p110-web-ui P3 (docs dialog): project/ProjectPage.tsx 14023 -> 14032.
  // P119 P2 task 12 (foreman ruling msg_8b9808f79e1c, no new imports): FormPage.tsx 24510 -> 24725, ItemPage.tsx 20378 -> 20400, MoveTo.tsx 6533 -> 6631, dialogs.tsx 3901 -> 3995, AttachmentsCard.tsx 3448 -> 3453, stages.tsx 4718 -> 4904, approvals.tsx 3284 -> 3298, NeedsPage.tsx 6298 -> 6300, ProjectPage.tsx 13004 -> 13005.
  // P119 P2 task 14 (foreman ruling msg_8b9808f79e1c, no new imports; Docs tab and test cases hidden on a Task without QA, unknown-default form fix, Approvals trigger wraps at 320 px): ItemPage.tsx 20400 -> 20432, MoveTo.tsx 6631 -> 6635, dialogs.tsx 3995 -> 3998, stages.tsx 4904 -> 4922, approvals.tsx 3298 -> 3299; routes /items/:id 65025 -> 65045, /items/:id/threads 70779 -> 70799, /items/:id/threads+compose 75583 -> 75603, /items/:id+stage 69929 -> 69967, /items/:id/docs 68191 -> 68229, /items/:id/reports 67588 -> 67617, /items/:id/attachments/:at 74899 -> 74936, /items/:id/attachments/:at+note 79904 -> 79945, /items/:id/assignments 68289 -> 68316.
  // P119 P2 independent-review fixes (foreman ruling msg_8b9808f79e1c, no new imports; Docs tab with no kinds, legacy QA as rules legacy_qa, chunk-hash churn): FormPage.tsx 24725 -> 24731, ItemPage.tsx 20432 -> 20437, MoveTo.tsx 6635 -> 6640, move/dialogs.tsx 3998 -> 4003, AttachmentsCard.tsx 3453 -> 3454, stages.tsx 4922 -> 4935, approvals.tsx 3299 -> 3303, project/dialogs.tsx 3511 -> 3512; routes /items/:id 65045 -> 65061, /items/:id/threads 70799 -> 70816, /items/:id/threads+compose 75603 -> 75620, /items/:id+stage 69967 -> 69996, /items/:id/docs 68229 -> 68257, /items/:id/reports 67617 -> 67645, /items/:id/attachments/:at 74936 -> 74952, /items/:id/attachments/:at+note 79945 -> 79963, /items/new 66193 -> 66197, /items/:id/edit 66193 -> 66197, /system 52745 -> 52748, /items/:id/assignments 68316 -> 68329.
  // upload-safety-flake (useItem.set drops an out-of-order older command view): FormPage.tsx 24118 -> 24168, ItemPage.tsx 17400 -> 17461.
  // docs/specs/2026-12-06-p110-web-ui P1 review rework (chunk-hash churn from the entry board.css line, no new imports): item/ItemPage.tsx 20437 -> 20438, attach/AttachmentsCard.tsx 3454 -> 3456, needs/NeedsPage.tsx 6300 -> 6301.
  // PR 95 (R4-7 texts and F1 `head-required` text, chunk-hash churn; merged with main #96 and #98): form/FormPage.tsx 24731 -> 24736, item/ItemPage.tsx 20475 -> 20476, move/MoveTo.tsx 6640 -> 6648, move/dialogs.tsx 4003 -> 4013, project/ProjectPage.tsx 14023 -> 14025.
  "src/form/FormPage.tsx": 27339,
  "src/item/ItemPage.tsx": 23784,
  "src/move/MoveTo.tsx": 6684,
  "src/move/dialogs.tsx": 4028,
  "src/threads/ThreadsTab.tsx": 12349,
  "src/threads/Composer.tsx": 8206,
  "src/attach/AttachmentsCard.tsx": 3506,
  "src/attach/upload.tsx": 3199,
  "src/docs/DocsTab.tsx": 9583,
  "src/reports/ReportsTab.tsx": 8522,
  "src/annotate/AnnotateView.tsx": 16951,
  "src/annotate/NoteEditor.tsx": 7906,
  "src/item/stages.tsx": 4949,
  "src/item/approvals.tsx": 3395,
  "src/item/confirm.tsx": 5107,
  "src/item/ConfirmDialog.tsx": 1738,
  "src/board/search.ts": 332,
  "src/board/legacy.ts": 392,
  "src/board/swipe.ts": 516,
  "src/ui/diagram.ts": 1566466,
  "src/item/changes.tsx": 3844,
  "src/needs/NeedsPage.tsx": 6394,
  "src/project/ProjectPage.tsx": 16303,
  "src/project/CharterEditor.tsx": 7603,
  "src/project/dialogs.tsx": 3592,
  "src/project/History.tsx": 902,
  "src/system/SystemPage.tsx": 15754,
  "src/assign/AssignTab.tsx": 13996,
};
/** @type {Record<string, string[]>} */
export const ROUTES = {
  "/board": ["src/board/search.ts"],
  "/items/:id": ["src/item/ItemPage.tsx", "src/attach/AttachmentsCard.tsx"],
  "/items/:id/threads": ["src/item/ItemPage.tsx", "src/threads/ThreadsTab.tsx"],
  "/items/:id/threads+compose": [
    "src/item/ItemPage.tsx",
    "src/threads/ThreadsTab.tsx",
    "src/threads/Composer.tsx",
  ],
  "/items/:id+stage": [
    "src/item/ItemPage.tsx",
    "src/attach/AttachmentsCard.tsx",
    "src/item/stages.tsx",
  ],
  "/items/:id/docs": ["src/item/ItemPage.tsx", "src/docs/DocsTab.tsx"],
  "/items/:id/reports": ["src/item/ItemPage.tsx", "src/reports/ReportsTab.tsx"],
  "/items/:id/attachments/:at": ["src/item/ItemPage.tsx", "src/annotate/AnnotateView.tsx"],
  "/items/:id/attachments/:at+note": [
    "src/item/ItemPage.tsx",
    "src/annotate/AnnotateView.tsx",
    "src/annotate/NoteEditor.tsx",
  ],
  "/items/new": ["src/form/FormPage.tsx"],
  "/items/:id/edit": ["src/form/FormPage.tsx"],
  "/needs-you": ["src/needs/NeedsPage.tsx"],
  "/projects": ["src/project/ProjectPage.tsx"],
  "/projects/:key": ["src/project/ProjectPage.tsx"],
  "/system": ["src/system/SystemPage.tsx"],
  "/settings": ["src/system/SystemPage.tsx"],
  "/items/:id/assignments": ["src/item/ItemPage.tsx", "src/assign/AssignTab.tsx"],
};

/** @param {string} dir */
export function measure(dir) {
  const files = [];
  for (const entry of readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile() || !/\.(js|css)$/.test(entry.name)) continue;
    const file = join(entry.parentPath, entry.name);
    files.push({
      file: relative(dir, file),
      gzip: gzipSync(readFileSync(file), { level: 9 }).length,
    });
  }
  files.sort((a, b) => a.file.localeCompare(b.file));
  return { files, total: files.reduce((sum, f) => sum + f.gzip, 0) };
}

/**
 * Files `index.html` loads up front: script src, stylesheet and modulepreload hrefs, dist-relative.
 * shortcut: regex over Vite's own index.html output, breaks on hand-written HTML with odd quoting or comments; switch to an HTML parser if index.html stops being Vite-generated.
 * @param {string} dir
 */
export function entryFiles(dir) {
  const html = readFileSync(join(dir, "index.html"), "utf8");
  const attr = (/** @type {string} */ tag, /** @type {string} */ name) =>
    tag.match(new RegExp(`\\s${name}=["']([^"']*)["']`))?.[1];
  const refs = new Set();
  let module = false;
  for (const [tag] of html.matchAll(/<(script|link)\b[^>]*>/g)) {
    let ref;
    if (tag.startsWith("<script")) {
      ref = attr(tag, "src");
      if (ref && attr(tag, "type") === "module") module = true;
    } else if (["stylesheet", "modulepreload"].includes(attr(tag, "rel") ?? "")) {
      ref = attr(tag, "href");
    }
    if (ref) refs.add(normalize(ref.replace(/^\//, "")));
  }
  if (!module) throw new Error('index.html has no <script type="module" src>');
  return refs;
}

/**
 * @typedef {{ file: string, src?: string, name?: string, isEntry?: boolean, isDynamicEntry?: boolean,
 *   imports?: string[], dynamicImports?: string[], css?: string[], assets?: string[] }} Chunk
 */

/**
 * Lazy groups from a Vite manifest: one per dynamic entry, its file + css + transitive non-entry imports.
 * A chunk counts as a dynamic entry when flagged or dynamically imported: Vite drops the flag and `src`
 * on a dynamic target that is also imported statically, so such a chunk is keyed by the cap whose file name matches its `name`.
 * A static import of another dynamic entry with its own cap is not walked when the importing group is on a route:
 * it is listed in `skips`, and `check` fails any route that has the importing group without the imported one
 * (foreman msg_663362afa283). A group on no route walks it, so its cap counts the imported bytes (foreman msg_e01fca2417da).
 * A `?worker&url` bundle (mermaid's frame) has no chunks in the manifest, only an asset: all of `loose` counts in the group with that asset.
 * @param {Record<string, Chunk>} manifest
 * @param {Set<string>} entry dist-relative files index.html loads
 * @param {string[]} loose .js files in dist that are no chunk of the manifest
 */
export function groups(manifest, entry, loose = []) {
  const dynamic = new Set(Object.values(manifest).flatMap((c) => c.dynamicImports ?? []));
  for (const [key, c] of Object.entries(manifest)) if (c.isDynamicEntry) dynamic.add(key);
  const isEntry = (/** @type {string} */ key) => entry.has(normalize(manifest[key].file));
  const srcOf = (/** @type {string} */ key) => {
    const c = manifest[key];
    return c.src ?? Object.keys(CAPS).find((k) => basename(k, extname(k)) === c.name) ?? key;
  };
  const capped = (/** @type {string} */ key) => dynamic.has(key) && srcOf(key) in CAPS;
  /** @type {Map<string, Set<string>>} */
  const out = new Map();
  /** @type {Map<string, Set<string>>} */
  const skips = new Map();
  for (const key of dynamic) {
    const src = srcOf(key);
    const onRoute = Object.values(ROUTES).some((srcs) => srcs.includes(src));
    const files = new Set();
    const skipped = new Set();
    const seen = new Set();
    const walk = (/** @type {string} */ k) => {
      if (seen.has(k)) return;
      seen.add(k);
      const chunk = manifest[k];
      for (const f of [chunk.file, ...(chunk.css ?? [])]) files.add(normalize(f));
      for (const i of chunk.imports ?? []) {
        if (isEntry(i)) continue;
        if (onRoute && i !== key && capped(i)) skipped.add(srcOf(i));
        else walk(i);
      }
      if (chunk.assets?.some((f) => f.endsWith(".js"))) for (const f of loose) files.add(f);
    };
    walk(key);
    out.set(src, files);
    if (skipped.size) skips.set(src, skipped);
  }
  const grouped = new Set([...out.values()].flatMap((s) => [...s]));
  const orphans = [...Object.values(manifest).map((c) => normalize(c.file)), ...loose].filter(
    (f) => f.endsWith(".js") && !entry.has(f) && !grouped.has(f),
  );
  return { groups: out, orphans, skips };
}

/** @param {string} dir */
export function check(dir) {
  /** @type {string[]} */
  const lines = [];
  /** @type {string[]} */
  const errors = [];
  const vite = join(dir, ".vite");
  const manifestPath = join(vite, "manifest.json");
  let manifest;
  if (existsSync(manifestPath)) manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
  else errors.push(`manifest missing: ${manifestPath}`);
  rmSync(vite, { recursive: true, force: true });
  let entry;
  try {
    entry = entryFiles(dir);
  } catch (e) {
    errors.push(e instanceof Error ? e.message : String(e));
  }
  if (!manifest || !entry) return { lines, errors };

  const { files, total } = measure(dir);
  const size = new Map(files.map((f) => [f.file, f.gzip]));
  const sum = (/** @type {Iterable<string>} */ fs) => {
    let n = 0;
    for (const f of fs) n += size.get(f) ?? 0;
    return n;
  };
  for (const f of files) {
    lines.push(
      `${String(f.gzip).padStart(8)}  ${entry.has(f.file) ? "entry" : "lazy "}  ${f.file}`,
    );
  }
  const chunks = new Set(Object.values(manifest).map((c) => normalize(c.file)));
  const loose = files
    .map((f) => f.file)
    .filter((f) => f.endsWith(".js") && !entry.has(f) && !chunks.has(f));
  const { groups: built, orphans, skips } = groups(manifest, entry, loose);
  const pad = (/** @type {number} */ n) => String(n).padStart(8);
  for (const src of new Set([...Object.keys(CAPS), ...built.keys()])) {
    const cap = CAPS[/** @type {keyof typeof CAPS} */ (src)];
    const g = built.get(src);
    const bytes = g ? sum(g) : 0;
    lines.push(`${pad(bytes)}  group ${src} (cap ${cap ?? "none"})${g ? "" : " (not built)"}`);
    if (cap === undefined) errors.push(`dynamic entry ${src} has no cap`);
    else if (bytes > cap) errors.push(`group ${src} over cap by ${bytes - cap} B`);
  }
  for (const f of orphans) errors.push(`chunk ${f} is in no group`);
  for (const [path, srcs] of Object.entries(ROUTES)) {
    const bytes = sum(new Set([...entry, ...srcs.flatMap((s) => [...(built.get(s) ?? [])])]));
    const cap = ROUTE_CAPS[/** @type {keyof typeof ROUTE_CAPS} */ (path)] ?? ROUTE_BUDGET;
    lines.push(`${pad(bytes)}  route ${path} (cap ${cap})`);
    if (bytes > cap) errors.push(`route ${path} over cap by ${bytes - cap} B`);
    for (const s of srcs)
      for (const i of skips.get(s) ?? [])
        if (!srcs.includes(i)) errors.push(`route ${path} has ${s} without ${i}, which it imports`);
  }
  const entryTotal = sum(entry);
  lines.push(`${pad(entryTotal)}  entry (budget ${ENTRY_BUDGET})`);
  if (entryTotal > ENTRY_BUDGET) errors.push(`entry over budget by ${entryTotal - ENTRY_BUDGET} B`);
  lines.push(`${pad(total)}  total (no cap)`);
  return { lines, errors };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { lines, errors } = check(
    process.argv[2] ?? fileURLToPath(new URL("../dist", import.meta.url)),
  );
  for (const l of lines) console.log(l);
  for (const e of errors) console.error(e);
  if (errors.length) process.exit(1);
}
