# Epistesys 7.2.0-beta.1

## 日本語

有限の明示入力に対して、同一候補の写像保存損失・逆写像・反例と補助観測を F1/F2 原式につなぎました。入力の制約と起動例は[有限 product のガイド](epistesys-finite-product-original-score.md)を参照してください。

これは限定した入力に対する診断です。通常の会話は自動採点しません。必須の保存条件が崩れた場合や観測が欠けた場合は値を保留します。予測は与えられた別トレースに対する局所リプレイで、実時刻・盲検・一般化の証拠ではありません。

版番号更新前のコードでは、Windows / Rust 1.98.0 / locked offline / no-default-features の全体回帰で 2,613 件合格、失敗 0 件、83 件未実行でした。途中の外部 Cargo 検証の失敗 2 件は、同じコードの直接再試験と後続全体試験では再現しませんでした。配布物、Dot、認証済み Codex の実セッションはこの試験の範囲外です。

## English

The original F1/F2 formulas now accept mapping-preservation loss, inverse mapping, counterexamples, and supplemental observations for the same candidate under explicitly declared finite input. See the [finite product guide](epistesys-finite-product-original-score.md) for constraints and invocation.

This is a bounded diagnostic, not automatic scoring of ordinary conversation. Failed preservation or missing observations prevent a scalar. Prediction is local replay against a separately Given trace, not evidence of real-time, blind, or generalizable prediction.

Before version stamping, the Windows Rust 1.98.0 locked/offline no-default-features workspace run passed 2,613 tests; none failed and 83 were ignored. Two earlier external Cargo failures did not recur in a direct retest or the subsequent full run on the same source. Distribution and real Dot/authenticated Codex host pickup are outside that test scope.
