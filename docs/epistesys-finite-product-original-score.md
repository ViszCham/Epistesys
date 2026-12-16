# 有限 product の F1/F2 接続 / Finite-product F1/F2 bridge

## 日本語

`product_cost::evaluate_original_product_current` は、同じ生存中の有限 product の基線・候補から得た写像保存損失（時間・空間）、完全な符号化ビット数、逆写像の一致、実測の反例リスクを元の F1/F2 式につなぐ。候補・基線・予約が異なる場合は拒否する。時間・空間いずれかの必須保存条件を満たさない候補は、創造性の値で相殺できない。圧縮益は、元と候補の有限意味表現が一致し、逆写像に成功した場合に限る。

必要な補助指標は、同じ有効な予約下の具体的な観測オーナーから受け取る。6 つの主体フィールドが一致しなければ別候補として拒否し、独立した表現同士を同一と見なして付け替えない。欠けた指標は 0 にせず、`MissingMetrics` または式の NoScalar/エラーを返す。生存中の有限データと宣言済み係数に対する診断用演算であり、自然言語の意味保存、独立した検証、推薦、ホスト適用を証明しない。

Windows のネイティブ有限 product 試験は保存違反、同一候補と別候補、プロファイル不一致、キャンセル、欠測を実オーナーで確認する。全入力が揃った際に元の二式を呼び出して値を返す経路は別の合成試験で確認する。全指標を同一 product から一括生成する本番経路と、その実測スコアは未検証。

反例評価の候補 ID は、現在の有限候補の意味表現とネイティブ識別情報から導出する。外部で別候補に付けた識別子が同じ予約にあっても受理しない。

基線の実測ビット数から採点プロファイルを固定したうえで、capture_original_product_profile_current と ``measure_original_product_pair_current`` により、同じ候補コストを一度だけ測り、F1/F2を個別に評価できる。厳密な有限意味表現の往復一致から構造保存を算出する場合は、専用の定義をプロファイルで選ぶ必要がある。

## English

The runtime bridge connects live finite temporal/spatial preservation, full bundle cost, map-back and counterexample risk to the original F1/F2 formulas. A failed mandatory gate cannot be offset by creative gain. Compression is restricted to matching canonical finite meaning after a successful inverse.

The counterexample score identity is derived from the live semantic payload and native identity envelope, not a caller label. Supplemental measurements must come from live typed owners on the same reservation. All six subject fields must match; separately encoded subjects are not relabeled. Missing values are not zero. The diagnostic arithmetic proves neither natural-language preservation nor independent validation, recommendation or production deployment.

The paired entry point uses a profile captured from the measured baseline and one candidate cost execution. Exact round-trip structural preservation is opt-in with its own metric definition. Native finite-product tests cover blocked gates, mismatched candidates/profiles, cancellation and missing observations. A separate synthetic complete-input test reaches each original formula; it does not establish real all-metric scoring or a production caller.

## CLI

`epistesys-product-score --config-stdin` は、明示した有限の時空間モデルと一変数の論理式を、同じ候補として計測します。入力は `epistesys-given-product-score.v1` の JSON です。`tuple` には既存の `epistesys-given-tl-tuple.v1`、`atom` には ASCII 小文字の名前、`baseline`、`candidate`、`reference` には `atom`、`not_atom`、`true`、`false` のいずれかを指定します。`weights` は必須で、F1/F2、構造、再構成、効用の係数群と正のスケール、精度を明示します。既定係数はありません。

出力は実測したビット数、保存損失、再構成の一致、反例リスクと、両式の判定を分けます。未接続の指標があるため、この CLI は現時点で原式スコアを返しません。無関係な保存軸を自動で補ったり、未観測項目にゼロを入れたりしません。

The opt-in `epistesys-product-score --config-stdin` command accepts a Given finite spatiotemporal tuple, one Boolean variable, explicit baseline/candidate/reference expressions, and declared coefficient groups and scales. The response separates executed bundle costs, reconstruction, translation loss and counterexample risk from the F1/F2 outcome. Missing observers produce `no_scalar`, not a partial or zero-filled creativity score. Ordinary language and host decisions do not use this specialized command automatically.

`optional_boolean_probe: true` は、必須の時空間保存検査とは別に、一変数の真偽両方で基線と候補を実行し、応答が異なる割合を F1/F2 の意味配置距離に渡します。指定しなければ未測定のままです。有限の任意プローブだけを対象にし、文の意味の正しさや新規性全体を測るものではありません。

`optional_boolean_probe: true` registers the nonmandatory one-atom outcome suite. The runtime evaluates both assignments against the same verified baseline and candidate, contributes their disagreement fraction to the semantic-configuration distance in both formulas, and exposes that value separately. Omitting the flag leaves the metric unmeasured. This is not natural-language meaning validation or general creativity.


### Optional declared context and archive

`mutable_context` declares up to 32 distinct mutable Boolean facts for the
baseline and candidate under the same universe. Each row has `fact` (1 to
32 lowercase ASCII letters or underscores), `baseline`, and `candidate`.
ContextDistance is the exact unit-weight K3 distance between the sets of true
facts. Omitting the field leaves ContextDistance unmeasured; declaring an
empty universe explicitly results in zero distance. This input does not
establish the truth or completeness of natural-language premises.

`construction_archive` declares 1 to 16 expressions in the same finite
language. Knownness is exact canonical singleton similarity against the
archive, not real-world familiarity. An omitted archive leaves this axis
unmeasured. Neither input creates a recommendation or a release verdict.

### Optional closed Boolean bridge

`boolean_bridge` declares `invert_forward` and `invert_inverse` for a
single Boolean input port. The product owner executes both directions on
both valuations and evaluates each live candidate expression after the
forward mapping against the baseline expression on the source input.
An invalid round trip blocks scoring. With a valid round trip, Compatibility
is the fraction of equal use results. This is evidence only for the declared
one-port bridge, not for other runtime interfaces or the original text.
Omission supplies no Compatibility observation. With all other F1 leaves
observed, this profile can return bounded uncalibrated F1 arithmetic;
it does not enable F2 or a recommendation.

### Optional fixed framework measurement

`fixed_framework_probe: true` measures the F2 framework distance only
when the live pair has the checked one-port bridge and both expressions
are executable in the same closed one-atom Boolean interpreter with no
background axioms. It applies K3 to the common canonical signature
and obtains zero. Changed expressions can still have different semantic
configurations. Different logic frameworks are not supported by this
bounded observer. With no bridge or no opt-in, this metric is not observed.

### Optional finite coverage goal

`coverage_goal` is a declared Boolean expression in the same finite
language. It supplies one complete solution query, not a scalar or
outcome list. The same fixed goal is evaluated over both valuations and
both live candidates are checked against those outcomes under equal scope.
Solving only one valuation does not pass the query. The paired gain is
+1 (newly solved), 0 (unchanged), or -1 (no longer solved). It is reported
in `observation.coverage_gain` and consumed by F2. The separate
`reference` still drives counterexample risk. These are shared-kernel
Given checks, not independent external holdouts. With the goal omitted
or outside the supported framework, coverage remains unobserved.

### Optional finite redundancy

`redundancy_probe: true` checks the actual target's Boolean conclusion,
treating a top-level conjunction as a list of assertions in one fixed role.
Each assertion is evaluated at both valuations; checked equal truth tables
form one equivalence class. The penalty is the number of duplicates divided
by the total number of assertions. `repeated_atom` asserts the named atom
twice and allows the redundancy path to be exercised without changing the
Boolean solution. This profile does not merge different roles or infer
natural-language equivalence. Omission leaves redundancy unmeasured.

### Optional legacy checks

`optional_legacy` is an array of two optional expected Boolean outcomes,
ordered by the input valuations false then true. A null excludes that
valuation from the fixed suite; two nulls are rejected. The same suite is
run on both live expressions. F2 uses the candidate's failure fraction for
BreakCost and the CLI separately reports the baseline's failure fraction
so already-broken expectations are visible. This suite is explicitly soft,
does not establish independent external validation, and cannot alter any
required preservation or map-back gate.

Optional `solve_goal: [bool; 2]` declares a nonempty set of permitted root
witnesses (false, true in that order). With a verified explicit Boolean bridge,
each actual response searches both assignments in its native order under
the same two-evaluation budget and returns its first satisfying assignment.
The target witness is mapped back into root coordinates before a fixed
feasibility check that is separate from the search. A missing or infeasible witness fails the
query; absent goal or missing bridge leaves Solve unmeasured. The diagnostic
`solve_gain` is candidate success minus baseline success. This is an explicitly
Given, single-query observation. It is not the Coverage probe or external
solver validation, and makes no claim about other solution domains.

Optional migration_graph supplies Given nonsecurity conversion effort, not a
permission or external fact. States 0/1/2 are the live baseline, a staging
state for the pair, and the live candidate. Supply all six directed edge
dispositions in order 01,02,10,12,20,21 as "unknown", "excluded", or
{"steps": integer}, plus positive kappa_steps in the same unit.
The existing CR-BMEM owner measures the minimum path and normalizes it as
C/(C+kappa); an open catalog stays unmeasured. A closed disconnected catalog
has cost 1 and an explicit Disconnected reason. No generic byte or timing
proxy is used.

Optional circuit_design pins outputs for false/true and a cap of 0 to 32
logical gates. Both live candidate netlists are simulated on both inputs;
a design passes only if both outputs match and its NOT and binary-equivalent
AND/OR gate count is within the cap. Wire and literal inputs do not consume
gates. The exact signed difference in these binary checks is design_gain;
this measures only the declared finite design, not physical chip area.

Optional explanation_goal pins a separate certificate-validation query in
which the named atom is the only premise. The candidate supplies its actual
conclusion. The adapter supports a direct premise and a two-conjunct
introduction; it submits the resulting steps to the native checker.
A matching conclusion with invalid steps does not pass. The signed change
in checked success is explain_gain. This is not a natural-language
explanation benchmark and implies no general explanatory ability.

Optional reframe_goal supplies a fixed two-case root-output oracle. With a
checked reversible Boolean coordinate bridge, it counts root queries that
failed before and still fail with the candidate in the original view but
pass when evaluated through the changed coordinate and mapped back. An
identity view contributes zero, and an absent bridge leaves it unmeasured.
This bounded coordinate experiment is not unrestricted perspective change.

Optional bridge_actions declares the two root queries for a finite control
interface, each expecting "release" or "engage" for root false and true.
The baseline uses the registered direct adapter; the candidate runs through
the checked Boolean input mapping and the fixed typed action adapter. Bridge
gain compares actual action success, not the presence or count of mappings.
Identity input mapping is permitted. This bridge covers only this declared
two-action interface; it does not exercise physical hardware.

Optional rebind_goal pins the root use of one Boolean source unit.
This profile recognizes a direct-input to derived-inverted-signal binding,
not a label change. It executes both assignments with the reversible bridge,
requires the new role to consume the slot, checks round-trip and the fixed
root use, then reports the resulting binary fraction. This profile does not
measure arbitrary module or program-IR rebinding.

Optional transfer_goal specifies a separate, two-input finite validation
task in 00/01/10/11 order. Its fixed root mapping feeds the parity of the two
inputs into each unchanged one-input candidate. Both candidates are run
zero-shot on all four cases with equal resources. Single-input or constant
targets are rejected; the whole table must pass. This narrow explicit
protocol does not claim statistical holdout independence or generalization
to different kinds of tasks.

`prediction_replay_labels` optionally declares two observed validation outcomes
(false/true predictor inputs, in that order; null is unknown). Actual baseline
and candidate Boolean programs yield probabilities 0 or 1 before the native
owner evaluates the separate replay trace and computes paired Brier gain.
This is a retrospective local Given replay, not a blind holdout, externally
timed forecast, or an assertion about natural-language predictions.

The regular `lc631-dgcl-run` command can explicitly select the same typed
adapter using `--finite-product-score --config-stdin`. The input and response
are identical to the dedicated command. Neither ordinary prompt text nor a
JSON-looking prompt automatically enables the finite scoring profile.
