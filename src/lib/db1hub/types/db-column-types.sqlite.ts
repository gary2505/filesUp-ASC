// 🔍 SEARCH: "sqlite column type spec" | "sqlite type affinity"
// CRITICAL for next agent:
// 1) Two groups: "Normal" (5 base affinities) and "STRICT" (6 strict types)
// 2) Filter logic in CreateTablePanel uses strictAllowed + strictOnly per-type flags:
//    - non-strict mode: hide types where strictOnly=true  → shows "Normal" group only
//    - strict mode:     hide types where !strictAllowed   → shows "STRICT" group only
// 3) AUTOINCREMENT is only valid on INTEGER PRIMARY KEY — enforced by supportsAutoincrement
// 4) This file self-registers — just import it once at app startup or in CreateTablePanel
import { registerDriver, type DbDriverColumnSpec } from './db-column-types';

const SQLITE_SPEC: DbDriverColumnSpec = {
	driver: 'sqlite',
	label: 'SQLite',
	defaultType: 'TEXT',

	collations: ['BINARY', 'NOCASE', 'RTRIM'],

	supportsSchemas: true,
	schemaNames: ['main', 'temp'],

	advancedOptions: [
		{ key: 'withoutRowid', label: 'WITHOUT ROWID', description: 'No hidden SQLite rowid. The primary key is used instead.', descriptionKey: "ui.copy.no_hidden_sqlite_rowid_the_primary_key_is_used_instead" /* No hidden SQLite rowid. The primary key is used instead. */ },
		{ key: 'strict',       label: 'STRICT',        description: 'Use STRICT for stronger type checking and more predictable SQL behavior.', descriptionKey: "ui.copy.use_strict_for_stronger_type_checking_and_more_predictable_sql" /* Use STRICT for stronger type checking and more predictable SQL behavior. */ },
	],

	typeGroups: [
		// 🔍 SEARCH: "sqlite normal types" — shown only when STRICT is OFF
		{
			groupLabel: 'Normal', groupLabelKey: "ui.db1hub.normal" /* Normal */,
			types: [
				{
					label: 'INTEGER',
					sqlToken: 'INTEGER',
					description: 'Signed integer up to 8 bytes. Supports AUTOINCREMENT on PRIMARY KEY.', descriptionKey: "ui.copy.signed_integer_up_to_8_bytes_supports_autoincrement_on_primary" /* Signed integer up to 8 bytes. Supports AUTOINCREMENT on PRIMARY KEY. */,
					affinity: 'integer',
					supportsAutoincrement: true,
					supportsCollation: false,
				},
				{
					label: 'TEXT',
					sqlToken: 'TEXT',
					description: 'UTF-8 / UTF-16 text string.', descriptionKey: "ui.copy.utf_8_utf_16_text_string" /* UTF-8 / UTF-16 text string. */,
					affinity: 'text',
					supportsAutoincrement: false,
					supportsCollation: true,
				},
				{
					label: 'BLOB',
					sqlToken: 'BLOB',
					description: 'Raw binary data, stored exactly as-is.', descriptionKey: "ui.copy.raw_binary_data_stored_exactly_as_is" /* Raw binary data, stored exactly as-is. */,
					affinity: 'blob',
					supportsAutoincrement: false,
					supportsCollation: false,
				},
				{
					label: 'REAL',
					sqlToken: 'REAL',
					description: 'IEEE 754 8-byte floating point.', descriptionKey: "ui.copy.ieee_754_8_byte_floating_point" /* IEEE 754 8-byte floating point. */,
					affinity: 'real',
					supportsAutoincrement: false,
					supportsCollation: false,
				},
				{
					label: 'NUMERIC',
					sqlToken: 'NUMERIC',
					description: 'Stores as INTEGER or REAL if lossless, otherwise TEXT. Not allowed in STRICT tables.', descriptionKey: "ui.copy.stores_as_integer_or_real_if_lossless_otherwise_text_not" /* Stores as INTEGER or REAL if lossless, otherwise TEXT. Not allowed in STRICT tables. */,
					affinity: 'numeric',
					supportsAutoincrement: false,
					supportsCollation: false,
				},
			],
		},

		// 🔍 SEARCH: "sqlite strict types" — shown only when STRICT is ON
		// All 6 types allowed in STRICT tables (SQLite ≥ 3.37)
		{
			groupLabel: 'STRICT', groupLabelKey: "ui.copy.strict" /* STRICT */,
			types: [
				{
					label: 'INT',
					sqlToken: 'INT',
					description: 'Signed integer. STRICT-only alias (distinct from INTEGER affinity rules).', descriptionKey: "ui.copy.signed_integer_strict_only_alias_distinct_from_integer_affinity_rules" /* Signed integer. STRICT-only alias (distinct from INTEGER affinity rules). */,
					affinity: 'integer',
					supportsAutoincrement: true,
					supportsCollation: false,
					strictAllowed: true,
					strictOnly: true,
				},
				{
					label: 'INTEGER',
					sqlToken: 'INTEGER',
					description: 'Signed integer up to 8 bytes. Supports AUTOINCREMENT on PRIMARY KEY.', descriptionKey: "ui.copy.signed_integer_up_to_8_bytes_supports_autoincrement_on_primary" /* Signed integer up to 8 bytes. Supports AUTOINCREMENT on PRIMARY KEY. */,
					affinity: 'integer',
					supportsAutoincrement: true,
					supportsCollation: false,
					strictAllowed: true,
					strictOnly: true,
				},
				{
					label: 'REAL',
					sqlToken: 'REAL',
					description: 'IEEE 754 8-byte floating point.', descriptionKey: "ui.copy.ieee_754_8_byte_floating_point" /* IEEE 754 8-byte floating point. */,
					affinity: 'real',
					supportsAutoincrement: false,
					supportsCollation: false,
					strictAllowed: true,
					strictOnly: true,
				},
				{
					label: 'TEXT',
					sqlToken: 'TEXT',
					description: 'UTF-8 / UTF-16 text string.', descriptionKey: "ui.copy.utf_8_utf_16_text_string" /* UTF-8 / UTF-16 text string. */,
					affinity: 'text',
					supportsAutoincrement: false,
					supportsCollation: true,
					strictAllowed: true,
					strictOnly: true,
				},
				{
					label: 'BLOB',
					sqlToken: 'BLOB',
					description: 'Raw binary data, stored exactly as-is.', descriptionKey: "ui.copy.raw_binary_data_stored_exactly_as_is" /* Raw binary data, stored exactly as-is. */,
					affinity: 'blob',
					supportsAutoincrement: false,
					supportsCollation: false,
					strictAllowed: true,
					strictOnly: true,
				},
				{
					label: 'ANY',
					sqlToken: 'ANY',
					description: 'STRICT-only: accepts any value without coercion. Preserves the inserted type exactly.', descriptionKey: "ui.copy.strict_only_accepts_any_value_without_coercion_preserves_the_inserted" /* STRICT-only: accepts any value without coercion. Preserves the inserted type exactly. */,
					affinity: 'blob',
					supportsAutoincrement: false,
					supportsCollation: false,
					strictAllowed: true,
					strictOnly: true,
				},
			],
		},
	],

	identifierQuoteOpen:  '"',
	identifierQuoteClose: '"',
};

registerDriver(SQLITE_SPEC);

export { SQLITE_SPEC };
