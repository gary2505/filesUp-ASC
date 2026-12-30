// 🔍 SEARCH: "postgres column type spec" | "postgresql type registry"
// CRITICAL for next agent:
// 1) PostgreSQL has no type affinity — types are strict and enforced by the server
// 2) SERIAL / BIGSERIAL are legacy shorthand for sequences — supportsAutoincrement marks them
// 3) IDENTITY columns (GENERATED ALWAYS AS IDENTITY) is the modern replacement — use supportsAutoincrement too
// 4) Collation in PostgreSQL is per-column COLLATE "locale" — collations list provides common options
// 5) PostgreSQL supports IF NOT EXISTS on CREATE TABLE and schemas (search_path)
// 6) This file self-registers — import it once at startup or in CreateTablePanel
import { registerDriver, type DbDriverColumnSpec } from './db-column-types';

const POSTGRES_SPEC: DbDriverColumnSpec = {
	driver: 'postgres',
	label: 'PostgreSQL',
	defaultType: 'TEXT',

	collations: ['default', 'C', 'POSIX', 'en-US-x-icu', 'en-US-u-ks-level2'],

	supportsIfNotExists: true,
	supportsSchemas: true,
	schemaNames: ['public', 'pg_catalog', 'information_schema'],

	advancedOptions: [
		{
			key: 'unlogged',
			label: 'UNLOGGED',
			description: 'Table is not crash-safe (no WAL). Faster writes; data lost on crash.', descriptionKey: "ui.copy.table_is_not_crash_safe_no_wal_faster_writes_data" /* Table is not crash-safe (no WAL). Faster writes; data lost on crash. */,
		},
		{
			key: 'temporary',
			label: 'TEMPORARY',
			description: 'Session-scoped temporary table — dropped automatically on disconnect.', descriptionKey: "ui.copy.session_scoped_temporary_table_dropped_automatically_on_disconnect" /* Session-scoped temporary table — dropped automatically on disconnect. */,
		},
	],

	typeGroups: [
		// ── Integer types ────────────────────────────────────────────────
		{
			groupLabel: 'Integer', groupLabelKey: "ui.copy.integer" /* Integer */,
			types: [
				{
					label: 'SMALLINT',
					sqlToken: 'SMALLINT',
					description: '2-byte signed integer. Range: −32,768 to 32,767.', descriptionKey: "ui.copy.2_byte_signed_integer_range_32_768_to_32_767" /* 2-byte signed integer. Range: −32,768 to 32,767. */,
					affinity: 'smallint',
				},
				{
					label: 'INTEGER',
					sqlToken: 'INTEGER',
					description: '4-byte signed integer. Range: −2.1B to 2.1B.', descriptionKey: "ui.copy.4_byte_signed_integer_range_2_1b_to_2_1b" /* 4-byte signed integer. Range: −2.1B to 2.1B. */,
					affinity: 'integer',
				},
				{
					label: 'BIGINT',
					sqlToken: 'BIGINT',
					description: '8-byte signed integer. Range: −9.2×10¹⁸ to 9.2×10¹⁸.', descriptionKey: "ui.copy.8_byte_signed_integer_range_9_2_1018_to_9" /* 8-byte signed integer. Range: −9.2×10¹⁸ to 9.2×10¹⁸. */,
					affinity: 'bigint',
				},
				{
					label: 'SERIAL',
					sqlToken: 'SERIAL',
					description: '4-byte auto-incrementing integer (creates a sequence). Legacy — prefer IDENTITY.', descriptionKey: "ui.copy.4_byte_auto_incrementing_integer_creates_a_sequence_legacy_prefer" /* 4-byte auto-incrementing integer (creates a sequence). Legacy — prefer IDENTITY. */,
					affinity: 'integer',
					supportsAutoincrement: true,
				},
				{
					label: 'BIGSERIAL',
					sqlToken: 'BIGSERIAL',
					description: '8-byte auto-incrementing integer (creates a sequence). Legacy — prefer IDENTITY.', descriptionKey: "ui.copy.8_byte_auto_incrementing_integer_creates_a_sequence_legacy_prefer" /* 8-byte auto-incrementing integer (creates a sequence). Legacy — prefer IDENTITY. */,
					affinity: 'bigint',
					supportsAutoincrement: true,
				},
				{
					label: 'SMALLSERIAL',
					sqlToken: 'SMALLSERIAL',
					description: '2-byte auto-incrementing integer (creates a sequence).', descriptionKey: "ui.copy.2_byte_auto_incrementing_integer_creates_a_sequence" /* 2-byte auto-incrementing integer (creates a sequence). */,
					affinity: 'smallint',
					supportsAutoincrement: true,
				},
			],
		},

		// ── Floating-point ───────────────────────────────────────────────
		{
			groupLabel: 'Floating-point', groupLabelKey: "ui.copy.floating_point" /* Floating-point */,
			types: [
				{
					label: 'REAL',
					sqlToken: 'REAL',
					description: '4-byte IEEE 754 single-precision float.', descriptionKey: "ui.copy.4_byte_ieee_754_single_precision_float" /* 4-byte IEEE 754 single-precision float. */,
					affinity: 'real',
				},
				{
					label: 'DOUBLE PRECISION',
					sqlToken: 'DOUBLE PRECISION',
					description: '8-byte IEEE 754 double-precision float.', descriptionKey: "ui.copy.8_byte_ieee_754_double_precision_float" /* 8-byte IEEE 754 double-precision float. */,
					affinity: 'double precision',
				},
				{
					label: 'NUMERIC(p,s)',
					sqlToken: 'NUMERIC(10,2)',
					description: 'Exact decimal with user-specified precision and scale.', descriptionKey: "ui.copy.exact_decimal_with_user_specified_precision_and_scale" /* Exact decimal with user-specified precision and scale. */,
					affinity: 'numeric',
				},
				{
					label: 'DECIMAL(p,s)',
					sqlToken: 'DECIMAL(10,2)',
					description: 'Alias for NUMERIC — exact decimal.', descriptionKey: "ui.copy.alias_for_numeric_exact_decimal" /* Alias for NUMERIC — exact decimal. */,
					affinity: 'numeric',
				},
				{
					label: 'MONEY',
					sqlToken: 'MONEY',
					description: '8-byte monetary amount. Locale-aware. Avoid in portable schemas.', descriptionKey: "ui.copy.8_byte_monetary_amount_locale_aware_avoid_in_portable_schemas" /* 8-byte monetary amount. Locale-aware. Avoid in portable schemas. */,
					affinity: 'money',
				},
			],
		},

		// ── Text / character ─────────────────────────────────────────────
		{
			groupLabel: 'Text', groupLabelKey: "ui.copy.text" /* Text */,
			types: [
				{
					label: 'TEXT',
					sqlToken: 'TEXT',
					description: 'Variable-length string with no length limit. Preferred text type.', descriptionKey: "ui.copy.variable_length_string_with_no_length_limit_preferred_text_type" /* Variable-length string with no length limit. Preferred text type. */,
					affinity: 'text',
					supportsCollation: true,
				},
				{
					label: 'VARCHAR(n)',
					sqlToken: 'VARCHAR(255)',
					description: 'Variable-length string with length limit.', descriptionKey: "ui.copy.variable_length_string_with_length_limit" /* Variable-length string with length limit. */,
					affinity: 'text',
					supportsCollation: true,
				},
				{
					label: 'CHAR(n)',
					sqlToken: 'CHAR(1)',
					description: 'Fixed-length, blank-padded string.', descriptionKey: "ui.copy.fixed_length_blank_padded_string" /* Fixed-length, blank-padded string. */,
					affinity: 'text',
					supportsCollation: true,
				},
				{
					label: '"CHAR"',
					sqlToken: '"char"',
					description: 'Single byte (internal catalog type). Rarely used in user tables.', descriptionKey: "ui.copy.single_byte_internal_catalog_type_rarely_used_in_user_tables" /* Single byte (internal catalog type). Rarely used in user tables. */,
					affinity: 'text',
				},
			],
		},

		// ── Binary ───────────────────────────────────────────────────────
		{
			groupLabel: 'Binary', groupLabelKey: "ui.copy.binary" /* Binary */,
			types: [
				{
					label: 'BYTEA',
					sqlToken: 'BYTEA',
					description: 'Variable-length binary string. Hex-escaped in queries.', descriptionKey: "ui.copy.variable_length_binary_string_hex_escaped_in_queries" /* Variable-length binary string. Hex-escaped in queries. */,
					affinity: 'bytea',
				},
			],
		},

		// ── Boolean ──────────────────────────────────────────────────────
		{
			groupLabel: 'Boolean', groupLabelKey: "ui.copy.boolean_2" /* Boolean */,
			types: [
				{
					label: 'BOOLEAN',
					sqlToken: 'BOOLEAN',
					description: 'True/false. Accepts TRUE/FALSE, t/f, yes/no, 1/0.', descriptionKey: "ui.copy.true_false_accepts_true_false_t_f_yes_no_1" /* True/false. Accepts TRUE/FALSE, t/f, yes/no, 1/0. */,
					affinity: 'boolean',
				},
			],
		},

		// ── Date & time ──────────────────────────────────────────────────
		{
			groupLabel: 'Date & time', groupLabelKey: "ui.copy.date_time_2" /* Date & time */,
			types: [
				{
					label: 'DATE',
					sqlToken: 'DATE',
					description: 'Calendar date (year, month, day). No time zone.', descriptionKey: "ui.copy.calendar_date_year_month_day_no_time_zone" /* Calendar date (year, month, day). No time zone. */,
					affinity: 'date',
				},
				{
					label: 'TIME',
					sqlToken: 'TIME',
					description: 'Time of day without time zone.', descriptionKey: "ui.copy.time_of_day_without_time_zone" /* Time of day without time zone. */,
					affinity: 'time',
				},
				{
					label: 'TIMETZ',
					sqlToken: 'TIMETZ',
					description: 'Time of day with time zone.', descriptionKey: "ui.copy.time_of_day_with_time_zone" /* Time of day with time zone. */,
					affinity: 'timetz',
				},
				{
					label: 'TIMESTAMP',
					sqlToken: 'TIMESTAMP',
					description: 'Date and time without time zone.', descriptionKey: "ui.copy.date_and_time_without_time_zone" /* Date and time without time zone. */,
					affinity: 'timestamp',
				},
				{
					label: 'TIMESTAMPTZ',
					sqlToken: 'TIMESTAMPTZ',
					description: 'Date and time with time zone (recommended for most apps).', descriptionKey: "ui.copy.date_and_time_with_time_zone_recommended_for_most_apps" /* Date and time with time zone (recommended for most apps). */,
					affinity: 'timestamptz',
				},
				{
					label: 'INTERVAL',
					sqlToken: 'INTERVAL',
					description: 'Time span (e.g., \'1 year 2 months\').', descriptionKey: "ui.copy.time_span_e_g_1_year_2_months" /* Time span (e.g., '1 year 2 months'). */,
					affinity: 'interval',
				},
			],
		},

		// ── JSON ─────────────────────────────────────────────────────────
		{
			groupLabel: 'JSON', groupLabelKey: "ui.copy.json" /* JSON */,
			types: [
				{
					label: 'JSON',
					sqlToken: 'JSON',
					description: 'Stores JSON text. Validates on insert. No indexing.', descriptionKey: "ui.copy.stores_json_text_validates_on_insert_no_indexing" /* Stores JSON text. Validates on insert. No indexing. */,
					affinity: 'json',
				},
				{
					label: 'JSONB',
					sqlToken: 'JSONB',
					description: 'Binary JSON. Indexable (GIN). Preferred over JSON for queries.', descriptionKey: "ui.copy.binary_json_indexable_gin_preferred_over_json_for_queries" /* Binary JSON. Indexable (GIN). Preferred over JSON for queries. */,
					affinity: 'jsonb',
				},
			],
		},

		// ── UUID ─────────────────────────────────────────────────────────
		{
			groupLabel: 'UUID', groupLabelKey: "ui.copy.uuid" /* UUID */,
			types: [
				{
					label: 'UUID',
					sqlToken: 'UUID',
					description: '128-bit universally unique identifier. Use gen_random_uuid() for default.', descriptionKey: "ui.copy.128_bit_universally_unique_identifier_use_gen_random_uuid_for" /* 128-bit universally unique identifier. Use gen_random_uuid() for default. */,
					affinity: 'uuid',
				},
			],
		},

		// ── Network / special ────────────────────────────────────────────
		{
			groupLabel: 'Network / Special', groupLabelKey: "ui.copy.network_special" /* Network / Special */,
			types: [
				{
					label: 'INET',
					sqlToken: 'INET',
					description: 'IPv4 or IPv6 address (with optional CIDR).', descriptionKey: "ui.copy.ipv4_or_ipv6_address_with_optional_cidr" /* IPv4 or IPv6 address (with optional CIDR). */,
					affinity: 'inet',
				},
				{
					label: 'CIDR',
					sqlToken: 'CIDR',
					description: 'IPv4 or IPv6 network address.', descriptionKey: "ui.copy.ipv4_or_ipv6_network_address" /* IPv4 or IPv6 network address. */,
					affinity: 'cidr',
				},
				{
					label: 'MACADDR',
					sqlToken: 'MACADDR',
					description: 'MAC address (6 bytes).', descriptionKey: "ui.copy.mac_address_6_bytes" /* MAC address (6 bytes). */,
					affinity: 'macaddr',
				},
				{
					label: 'POINT',
					sqlToken: 'POINT',
					description: 'Geometric point (x, y).', descriptionKey: "ui.copy.geometric_point_x_y" /* Geometric point (x, y). */,
					affinity: 'point',
				},
				{
					label: 'TSVECTOR',
					sqlToken: 'TSVECTOR',
					description: 'Full-text search document vector.', descriptionKey: "ui.copy.full_text_search_document_vector" /* Full-text search document vector. */,
					affinity: 'tsvector',
				},
				{
					label: 'TSQUERY',
					sqlToken: 'TSQUERY',
					description: 'Full-text search query.', descriptionKey: "ui.copy.full_text_search_query" /* Full-text search query. */,
					affinity: 'tsquery',
				},
			],
		},

		// ── Arrays ───────────────────────────────────────────────────────
		{
			groupLabel: 'Arrays', groupLabelKey: "ui.copy.arrays" /* Arrays */,
			types: [
				{
					label: 'TEXT[]',
					sqlToken: 'TEXT[]',
					description: 'Array of TEXT values.', descriptionKey: "ui.copy.array_of_text_values" /* Array of TEXT values. */,
					affinity: 'text[]',
				},
				{
					label: 'INTEGER[]',
					sqlToken: 'INTEGER[]',
					description: 'Array of INTEGER values.', descriptionKey: "ui.copy.array_of_integer_values" /* Array of INTEGER values. */,
					affinity: 'integer[]',
				},
				{
					label: 'JSONB[]',
					sqlToken: 'JSONB[]',
					description: 'Array of JSONB values.', descriptionKey: "ui.copy.array_of_jsonb_values" /* Array of JSONB values. */,
					affinity: 'jsonb[]',
				},
			],
		},
	],

	identifierQuoteOpen:  '"',
	identifierQuoteClose: '"',
};

// Self-registers on import
registerDriver(POSTGRES_SPEC);
