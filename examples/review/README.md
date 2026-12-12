# Review cards

The [changed-file reviewer](../../docs/CHANGED-FILE-REVIEW.md) can use [15 backend checks](../../crates/daf-review/knowledge/knowledge.json), [17 software checks](../../crates/daf-review/knowledge/software.json), [16 life science and health checks](../../crates/daf-review/knowledge/life.json), [11 physical science checks](../../crates/daf-review/knowledge/science.json) and [10 practice checks](../../crates/daf-review/knowledge/practice.json). These 69 cards use public references and original review questions. They guide evidence and software checks. They provide no clinical instructions. Each card describes a failure mode to verify against the diff. A filename can suggest a technology but cannot establish which library, database or version the application uses.

## Try it offline

From the DAF repository root with the CLI built, try these sample paths without sending code to a provider. The `knowledge` command uses the built-in packs and only reads the path names.

```sh
target/debug/daf knowledge --path technology/ai/run.py --knowledge-bytes 512
target/debug/daf knowledge --path db/postgres/001.sql --role security
cargo test --locked -p daf-review --test knowledge
```

To preview your own tracked changes, point the CLI at a Git repository with a nonempty diff. The `review` command requires an explicit choice of cards. Use `--builtin-knowledge` for the full collection or specify individual files as shown below. Loading the same card ID twice is an error.

```sh
target/debug/daf review --repo . --preview --context-lines 2 \
  --knowledge crates/daf-review/knowledge/knowledge.json \
  --knowledge crates/daf-review/knowledge/software.json --knowledge-bytes 2048
```

For `db/postgres/001.sql`, a correctness reviewer with 512 bytes gets `postgres.null-unique` first. At 1,024 bytes, `sql.null-filter` also fits. The security reviewer gets `postgres.row-policy`. The limit covers the framed cards in UTF-8 bytes. A model's token count also depends on the rest of the prompt and the tokenizer.

## Backend selectors and primary sources

| Stack | Extension or repository path | Correctness | Security |
| :--- | :--- | :--- | :--- |
| Rust | `rs` | [Tokio lock lifetime](https://tokio.rs/tokio/tutorial/shared-state) | [SQLx value binding](https://docs.rs/sqlx/latest/sqlx/struct.QueryBuilder.html) |
| Python | `py` | [asyncio cancellation](https://docs.python.org/3/library/asyncio-task.html) | [Django raw SQL](https://docs.djangoproject.com/en/5.2/topics/db/sql/) |
| Node.js | `js`, `ts` and their `c`/`m` variants | [pg transaction scope](https://node-postgres.com/features/transactions) | [pg dynamic identifiers](https://node-postgres.com/features/queries) |
| Go | `go` | [Rows.Err](https://go.dev/doc/database/querying) | [database/sql arguments](https://go.dev/doc/database/sql-injection) |
| Java | `java` | [JDBC close](https://docs.oracle.com/en/java/javase/21/docs/api/java.sql/java/sql/Connection.html) | [PreparedStatement reuse](https://docs.oracle.com/javase/tutorial/jdbc/basics/prepared.html) |
| SQL | `sql`, `psql` | [Nullable NOT IN](https://www.postgresql.org/docs/current/functions-subquery.html) | — |
| PostgreSQL | `psql` or a `postgres/` or `postgresql/` directory under `db/` or `migrations/` | [Nullable unique keys](https://www.postgresql.org/docs/current/ddl-constraints.html) | [Row policy bypass](https://www.postgresql.org/docs/current/ddl-rowsecurity.html) |
| SQLite | `db/sqlite/` or `migrations/sqlite/` | [Foreign key enforcement](https://www.sqlite.org/foreignkeys.html) | — |
| MySQL | `db/mysql/` or `migrations/mysql/` | [DDL commits](https://dev.mysql.com/doc/refman/8.4/en/implicit-commit.html) | — |

## Software selectors and primary sources

Pass `--knowledge crates/daf-review/knowledge/software.json` to use the software pack. To combine both packs, supply one `--knowledge` flag for each file. A directory match takes priority over an extension match. With a 512-byte budget for correctness checks on `technology/ai/run.py`, the generation limit check fits first. At 1,024 bytes the Python cancellation check also fits. A path like `technology/airflow/run.py` only matches the Python check.

Replace the sample directories below with your project paths. The debugging check is for interpreting authorized crash reports. The interoperability check covers authorized file format compatibility.

| Directory under `technology/` | Other matching extensions | Role | Check and source |
| :--- | :--- | :--- | :--- |
| `programming/` | `json` | correctness | [JSON object keys](https://www.rfc-editor.org/rfc/rfc8259) |
| `frontend/` | `jsx`, `tsx` | correctness | [React effect cleanup](https://react.dev/reference/react/useEffect) |
| `arvr/`, `ar/`, `vr/`, `webxr/` | — | correctness | [WebXR view count](https://www.w3.org/TR/webxr/) |
| `ai/` | — | correctness | [Transformers generation limits](https://huggingface.co/docs/transformers/en/main_classes/text_generation) |
| `ml/` | — | correctness | [scikit-learn data leakage](https://scikit-learn.org/stable/common_pitfalls.html) |
| `ollydbg/` | — | correctness | [Windows first-chance exceptions](https://learn.microsoft.com/en-us/windows/win32/debug/debugger-exception-handling) |
| `masm/` | `asm` | correctness | [MASM prolog declarations](https://learn.microsoft.com/en-us/cpp/assembler/masm/dot-endprolog?view=msvc-170) |
| `assembly/` | `asm`, `s` | correctness | [Windows x64 register preservation](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170) |
| `machine-code/`, `machinecode/` | — | correctness | [LLVM decode status](https://llvm.org/doxygen/classllvm_1_1MCDisassembler.html) |
| `memory/` | `c`, `cpp`, `h`, `hpp` | correctness | [Overlapping memory ranges](https://man7.org/linux/man-pages/man3/memcpy.3.html) |
| `powerbuilder/` | `srw`, `sru`, `srf` | correctness | [DataWindow event recursion](https://docs.appeon.com/pb2022r3/datawindow_reference/dwmeth_Update.html) |
| `delphi/` | `pas`, `dpr`, `dpk` | correctness | [Delphi object ownership](https://docwiki.embarcadero.com/Libraries/Athens/en/System.Generics.Collections.TObjectList) |
| `encryption/` | — | security | [AES-GCM nonce reuse](https://cryptography.io/en/latest/hazmat/primitives/aead/) |
| `cryptography/` | — | security | [Python HMAC comparison](https://docs.python.org/3/library/hmac.html) |
| `solidity/` | `sol` | correctness | [Solidity integer division](https://docs.soliditylang.org/en/latest/types.html) |
| `reverse-engineering/`, `interoperability/` | — | correctness | [Python binary record layout](https://docs.python.org/3/library/struct.html) |
| `cybersec/`, `cybersecurity/` | — | security | [OWASP log redaction](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html) |

## Adapt the cards

Copy the JSON to a reviewed location outside the target checkout. Remove unused technologies and adjust the directory prefixes to your layout. Extensions and paths match independently. To narrow a broad rule to one directory, replace its extensions with a `paths` array containing the repository-relative directory and trailing slash. A path selector matches every changed file underneath that directory.

Use stable IDs and cite the relevant API contract or a reviewed project decision. Keep secrets and customer data out of cards. Selected text and source labels can be sent to a provider during an actual review. DAF does not fetch the references. The tests check routing and size limits. Evaluating the effect on defect detection requires reviewed examples with known outcomes.
