export const UI_INDEX_VERSION = 5;
export const UI_INDEX_PURPOSE = 'Locate UI controls by ID, label, tooltip, or alias.';
export const isUiLocale = file => /^src\/lib\/features\/languages\/[a-z]{2}\.json$/.test(file);
export const isUiSource = file => /\.(?:svelte|jsx|tsx)$/.test(file) || isUiLocale(file);

const unknown = Symbol('runtime value');
const missing = Symbol('missing attribute');
const sourceText = value => typeof value === 'string' && value.trim() ? value : null;
const elementTypes = new Set(['RegularElement', 'SvelteElement', 'Component', 'SvelteComponent']);
const labelTags = new Set(['button', 'a', 'label', 'option', 'legend', 'summary', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6']);
const inlineTags = new Set(['span', 'strong', 'em', 'b', 'i', 'small', 'abbr', 'code', 'kbd']);

function tsSource(ts, file, source) {
  return ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
}

function readDictionary(file, source) {
  const locale = file.slice(file.lastIndexOf('/') + 1, -5);
  const dictionary = Object.entries(JSON.parse(source)).filter(([, value]) => typeof value === 'string');
  return [locale, dictionary];
}

// This models a small set of inert expressions. Unknown values must never turn
// into IDs by concatenation, by using a fallback, or by choosing a branch.
function evaluate(node, lookup, translate) {
  if (!node) return unknown;
  switch (node.type) {
    case 'Literal':
      return typeof node.value === 'string' || typeof node.value === 'boolean' || node.value === null ? node.value : unknown;
    case 'Identifier':
      return lookup(node.name);
    case 'TSAsExpression':
    case 'TSSatisfiesExpression':
    case 'TSNonNullExpression':
      return evaluate(node.expression, lookup, translate);
    case 'TemplateLiteral': {
      const values = node.expressions.map(part => evaluate(part, lookup, translate));
      return values.every(value => typeof value === 'string') ? node.quasis.map((part, i) => part.value.cooked + (values[i] ?? '')).join('') : unknown;
    }
    case 'BinaryExpression': {
      if (node.operator !== '+') return unknown;
      const left = evaluate(node.left, lookup, translate), right = evaluate(node.right, lookup, translate);
      return typeof left === 'string' && typeof right === 'string' ? left + right : unknown;
    }
    case 'LogicalExpression': {
      if (node.operator !== '??') return unknown;
      const value = evaluate(node.left, lookup, translate);
      return value == null ? evaluate(node.right, lookup, translate) : value;
    }
    case 'ConditionalExpression': {
      const value = evaluate(node.test, lookup, translate);
      return typeof value === 'boolean' ? evaluate(value ? node.consequent : node.alternate, lookup, translate) : unknown;
    }
    case 'CallExpression':
      return node.callee.type === 'Identifier' && node.arguments.length >= 1
        ? translate(node.callee.name, evaluate(node.arguments[0], lookup, translate)) : unknown;
    default:
      return unknown;
  }
}

function attribute(node, name) {
  // A later spread may override an earlier explicit attribute.
  for (const item of [...(node.attributes ?? [])].reverse()) {
    if (item.type === 'SpreadAttribute') return unknown;
    if (item.type === 'Attribute' && item.name === name) return item;
  }
  return missing;
}

function attributeValue(item, evaluateExpression) {
  if (item === missing) return undefined;
  if (item === unknown || item.value === true) return item === unknown ? unknown : true;
  const chunks = Array.isArray(item.value) ? item.value : [item.value];
  const values = chunks.map(chunk => chunk.type === 'Text' ? chunk.data : evaluateExpression(chunk.expression));
  if (values.length === 1) return values[0];
  return values.every(value => typeof value === 'string') ? values.join('') : unknown;
}

function bindings(pattern, add) {
  if (!pattern) return;
  if (pattern.type === 'Identifier') add(pattern.name);
  if (pattern.type === 'AssignmentPattern') bindings(pattern.left, add);
  if (pattern.type === 'RestElement') bindings(pattern.argument, add);
  if (pattern.type === 'ArrayPattern') for (const child of pattern.elements) bindings(child, add);
  if (pattern.type === 'ObjectPattern') for (const child of pattern.properties) bindings(child.value ?? child, add);
}

function describeSvelte(parse, file, source) {
  source = source.replace(/^\uFEFF/, '');
  const ast = parse(source, { modern: true });
  const constants = new Map(), props = new Map(), imports = new Map(), translators = new Set();
  for (const script of [ast.module, ast.instance]) {
    for (const statement of script?.content?.body ?? []) {
      if (statement.type === 'ImportDeclaration') {
        const specifier = statement.source.value;
        for (const item of statement.specifiers) {
          constants.delete(item.local.name);
          if (item.type === 'ImportDefaultSpecifier' && specifier.endsWith('.svelte')) imports.set(item.local.name, specifier);
          const languageModule = /^src\/lib\/features\/languages\/i18n(?:\.ts)?$/.test(importTarget(file, specifier) ?? '');
          if ((specifier === 'svelte-i18n' || languageModule) && ['_', 't', 'format', 'tFallback'].includes(item.imported?.name)) {
            translators.add('$' + item.local.name);
          }
        }
      }
      const declaration = statement.declaration ?? statement;
      if (declaration.type !== 'VariableDeclaration') continue;
      for (const { id, init } of declaration.declarations) {
        bindings(id, name => constants.delete(name));
        if (id.type === 'Identifier' && declaration.kind === 'const') constants.set(id.name, init);
        if (script === ast.instance && statement.type === 'ExportNamedDeclaration' && declaration.kind === 'let' && id.type === 'Identifier') {
          props.set(id.name, id.name);
        }
        if (script !== ast.instance || id.type !== 'ObjectPattern' || init?.type !== 'CallExpression' || init.callee.name !== '$props') continue;
        for (const property of id.properties) {
          if (property.type !== 'Property' || property.computed) continue;
          const local = property.value.type === 'AssignmentPattern' ? property.value.left : property.value;
          if (local.type === 'Identifier') props.set(local.name, property.key.name ?? property.key.value);
        }
      }
    }
  }

  const elements = [];
  function visit(node, shadowed = new Set()) {
    if (!node || typeof node !== 'object') return;
    if (Array.isArray(node)) { for (const child of node) visit(child, shadowed); return; }
    if (elementTypes.has(node.type)) elements.push({ node, shadowed });
    if (node.type === 'Fragment') {
      shadowed = new Set(shadowed);
      for (const child of node.nodes) {
        if (child.type === 'ConstTag') for (const declaration of child.declaration.declarations) bindings(declaration.id, name => shadowed.add(name));
        if (child.type === 'SnippetBlock') bindings(child.expression, name => shadowed.add(name));
      }
    }
    if (node.type === 'EachBlock' || node.type === 'AwaitBlock' || node.type === 'SnippetBlock') {
      shadowed = new Set(shadowed);
      for (const pattern of [node.context, node.value, node.error, ...(node.parameters ?? [])]) bindings(pattern, name => shadowed.add(name));
      if (typeof node.index === 'string') shadowed.add(node.index);
    }
    for (const [key, child] of Object.entries(node)) {
      if (key !== 'parent' && !['attributes', 'expression', 'declaration'].includes(key)) visit(child, shadowed);
    }
  }
  visit(ast.fragment);
  const starts = [0];
  for (let index = 0; index < source.length; index++) if (source[index] === '\n') starts.push(index + 1);
  const lineOf = offset => {
    let low = 0, high = starts.length;
    while (low + 1 < high) {
      const middle = (low + high) >>> 1;
      if (starts[middle] <= offset) low = middle;
      else high = middle;
    }
    return low + 1;
  };
  return { file, source, props, constants, imports, translators, elements, lineOf };
}

function resolver(component, shadowed, dictionary, values, usedProps) {
  const resolving = new Set();
  const translate = (name, key) => {
    if (!component.translators.has(name) || shadowed.has(name) || typeof key !== 'string') return unknown;
    const value = dictionary.get(key);
    return value !== undefined && !value.includes('{') ? value : unknown;
  };
  const lookup = name => shadowed.has(name) ? unknown : binding(name);
  const binding = name => {
    if (component.props.has(name)) {
      const prop = component.props.get(name);
      if (!values?.has(prop)) return unknown;
      usedProps.add(prop);
      return values.get(prop);
    }
    if (name === 'undefined' && !component.constants.has(name)) return undefined;
    if (!component.constants.has(name) || resolving.has(name)) return unknown;
    resolving.add(name);
    const value = evaluate(component.constants.get(name), binding, translate);
    resolving.delete(name);
    return value;
  };
  return expression => evaluate(expression, lookup, translate);
}

function visibleSvelte(nodes, resolve) {
  let text = '';
  for (const node of nodes ?? []) {
    if (node.type === 'Text') text += node.data;
    else if (node.type === 'ExpressionTag') {
      const value = resolve(node.expression);
      if (typeof value !== 'string') return unknown;
      text += value;
    } else if (node.type === 'IfBlock') {
      const test = resolve(node.test);
      if (typeof test !== 'boolean') return unknown;
      const value = visibleSvelte((test ? node.consequent : node.alternate)?.nodes, resolve);
      if (value === unknown) return unknown;
      text += value;
    } else if (node.type === 'RegularElement' && inlineTags.has(node.name) &&
        attribute(node, 'hidden') === missing && attribute(node, 'aria-hidden') === missing) {
      const value = visibleSvelte(node.fragment.nodes, resolve);
      if (value === unknown) return unknown;
      text += value;
    } else if (!['Comment', 'ConstTag'].includes(node.type) &&
        !(node.type === 'RegularElement' && (['svg', 'img', 'br'].includes(node.name) ||
          attribute(node, 'aria-hidden') !== missing || attribute(node, 'hidden') !== missing))) return unknown;
  }
  return text;
}

function makeEntry(file, line, tag, localized, dynamic, idExpression) {
  const [primary, ...translations] = localized;
  const id = dynamic ? null : sourceText(primary.id);
  const label = sourceText(primary.label)?.replace(/\s+/g, ' ').trim() ?? null;
  const tooltip = sourceText(primary.tooltip);
  const aliases = [...new Set([sourceText(primary.accessible), ...translations.flatMap(value =>
    [sourceText(value.label)?.replace(/\s+/g, ' ').trim(), sourceText(value.tooltip), sourceText(value.accessible)])])]
    .filter(value => value && value !== label && value !== tooltip);
  if (!id && !label && !tooltip && !aliases.length && !dynamic) return;
  return { id, label, tooltip, aliases, file, line, tag, resolution: dynamic && !id ? 'unresolved' : 'static',
    ...(dynamic && !id && idExpression ? { idExpression } : {}) };
}

function svelteEntry(component, { node, shadowed, line, idExpression }, dictionaries, call, values, usedProps = new Set()) {
  const attr = name => attribute(node, name);
  const idAttr = attr('id');
  const localized = dictionaries.map(dictionary => {
    const resolve = resolver(component, shadowed, dictionary, values, usedProps);
    const read = name => attributeValue(attr(name), resolve);
    const label = labelTags.has(node.name) || idAttr !== missing || attr('role') !== missing
      ? visibleSvelte(node.fragment?.nodes, resolve) : null;
    const tip = read('data-tip');
    return { id: read('id'), label: typeof label === 'string' && label.trim() ? label : read('label'), tooltip: tip === undefined ? read('title') : tip,
      accessible: read('aria-label') ?? read('ariaLabel') ?? read('placeholder') };
  });
  const dynamic = idAttr !== missing && (localized[0].id === unknown || localized.some(value => value.id !== localized[0].id));
  // CRITICAL for future agents: the original ID expression is source evidence
  // for a guarded lookup. Only a fully resolved ID belongs in the id field.
  return makeEntry(call?.file ?? component.file, call?.line ?? line, node.name, localized, dynamic,
    !call && dynamic ? idExpression : undefined);
}

function importTarget(file, specifier) {
  if (specifier.startsWith('$lib/')) return 'src/lib/' + specifier.slice(5);
  if (!specifier.startsWith('.')) return;
  const segments = file.split('/').slice(0, -1);
  for (const segment of specifier.split('/')) {
    if (segment === '..') segments.pop();
    else if (segment !== '.') segments.push(segment);
  }
  return segments.join('/');
}

function jsxEntries(ts, file, source) {
  const ast = tsSource(ts, file, source);
  if (ast.parseDiagnostics.length) throw new Error('UI_SOURCE_PARSE_FAILED');
  const entries = [];
  function value(expression) {
    if (!expression) return unknown;
    if (ts.isStringLiteralLike(expression)) return expression.text;
    if (ts.isParenthesizedExpression(expression) || ts.isAsExpression(expression)) return value(expression.expression);
    return unknown;
  }
  function visit(node) {
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const tag = node.tagName.getText(ast);
      if (/^[a-z][\w-]*$/.test(tag)) {
        function get(name) {
          for (const attr of [...node.attributes.properties].reverse()) {
            if (ts.isJsxSpreadAttribute(attr)) return unknown;
            if (attr.name.getText(ast) === name && attr.initializer) {
              return value(ts.isJsxExpression(attr.initializer) ? attr.initializer.expression : attr.initializer);
            }
          }
          return undefined;
        }
        const id = get('id');
        const children = ts.isJsxElement(node.parent) ? node.parent.children : [];
        const chunks = children.map(child => ts.isJsxText(child) ? child.text : ts.isJsxExpression(child) ? value(child.expression) : unknown);
        const label = (labelTags.has(tag) || id !== undefined) && chunks.every(chunk => typeof chunk === 'string') ? chunks.join('') : null;
        const dataTip = get('data-tip');
        const line = ast.getLineAndCharacterOfPosition(node.getStart(ast)).line + 1;
        const entry = makeEntry(file, line, tag, [{ id, label, tooltip: dataTip === undefined ? get('title') : dataTip,
          accessible: get('aria-label') }], id === unknown);
        if (entry) entries.push(entry);
      }
    }
    ts.forEachChild(node, visit);
  }
  visit(ast);
  return entries;
}

// Keep just the syntax read by the inert evaluator. Cache records carry no
// source bodies or script statements, and can be linked without parsing again.
function expressionRecord(node, identifiers) {
  if (!node) return null;
  const expression = child => expressionRecord(child, identifiers);
  const { type } = node;
  switch (type) {
    case 'Literal':
      return { type, value: typeof node.value === 'string' || typeof node.value === 'boolean' ? node.value : node.value === null ? null : undefined };
    case 'Identifier':
      identifiers.add(node.name);
      return { type, name: node.name };
    case 'TSAsExpression':
    case 'TSSatisfiesExpression':
    case 'TSNonNullExpression':
      return { type, expression: expression(node.expression) };
    case 'TemplateLiteral':
      return { type, expressions: node.expressions.map(expression), quasis: node.quasis.map(({ value }) => ({ value: { cooked: value.cooked } })) };
    case 'BinaryExpression':
    case 'LogicalExpression':
      return { type, operator: node.operator, left: expression(node.left), right: expression(node.right) };
    case 'ConditionalExpression':
      return { type, test: expression(node.test), consequent: expression(node.consequent), alternate: expression(node.alternate) };
    case 'CallExpression':
      if (node.callee.type === 'Identifier' && node.arguments.length >= 1) {
        return { type, callee: { type: 'Identifier', name: node.callee.name }, arguments: [expression(node.arguments[0])] };
      }
  }
  return { type: 'Unsupported' };
}

const indexedAttributes = new Set(['id', 'title', 'data-tip', 'aria-label', 'ariaLabel', 'placeholder', 'label', 'role', 'hidden', 'aria-hidden']);

function elementRecord(node, identifiers, componentUse = false, nested = false) {
  const expression = child => expressionRecord(child, identifiers);
  const fragment = value => value && { nodes: value.nodes.map(child => elementRecord(child, identifiers, false, true)) };
  const { type, name } = node;
  if (type === 'Text') return { type, data: node.data };
  if (type === 'ExpressionTag') return { type, expression: expression(node.expression) };
  if (type === 'IfBlock') return { type, test: expression(node.test), consequent: fragment(node.consequent), alternate: fragment(node.alternate) };
  if (elementTypes.has(type)) {
    const attributes = (node.attributes ?? []).flatMap(attr => {
      if (attr.type === 'SpreadAttribute') return [{ type: attr.type }];
      if (attr.type !== 'Attribute' || (!componentUse && !indexedAttributes.has(attr.name))) return [];
      const chunks = attr.value === true ? true : (Array.isArray(attr.value) ? attr.value : [attr.value]).map(chunk =>
        chunk.type === 'Text' ? { type: 'Text', data: chunk.data } : { type: chunk.type, expression: expression(chunk.expression) });
      return [{ type: attr.type, name: attr.name, value: chunks }];
    });
    const hasVisibleText = nested ? inlineTags.has(name) :
      labelTags.has(name) || attribute(node, 'id') !== missing || attribute(node, 'role') !== missing;
    return { type, name, attributes, fragment: !componentUse && hasVisibleText ? fragment(node.fragment) : undefined };
  }
  return { type };
}

function svelteRecord(component) {
  const identifiers = new Set();
  const elements = component.elements.map(({ node, shadowed }) => {
    const id = attribute(node, 'id');
    return { node: elementRecord(node, identifiers, node.type === 'Component'), shadowed: [...shadowed],
      line: component.lineOf(node.start), idExpression: id !== missing && id !== unknown ? component.source.slice(id.start, id.end) : undefined };
  });
  const constants = [];
  for (const name of identifiers) {
    if (component.constants.has(name)) constants.push([name, expressionRecord(component.constants.get(name), identifiers)]);
  }
  return { kind: 'svelte', elements, constants, props: [...component.props],
    imports: [...component.imports].map(([name, specifier]) => [name, importTarget(component.file, specifier) ?? null]),
    translators: [...component.translators] };
}

export async function updateUiIndex(sources, cachedRecords = {}, cachedEntries = [], isCurrent = () => true, yieldControl = async () => {}) {
  const [{ parse }, { default: ts }] = await Promise.all([import('svelte/compiler'), import('typescript')]);
  const records = Object.assign(Object.create(null), cachedRecords);
  const updatedRecords = Object.create(null);
  const check = () => { if (!isCurrent()) throw new Error('TURN_CHANGED'); };
  for (const [index, { path: file, text, warning }] of sources.entries()) {
    check();
    let record;
    try {
      if (warning) record = { kind: 'warning', warning };
      else if (isUiLocale(file)) {
        const [locale, dictionary] = readDictionary(file, text);
        record = { kind: 'locale', locale, dictionary: [...dictionary] };
      } else if (file.endsWith('.svelte')) record = svelteRecord(describeSvelte(parse, file, text));
      else record = { kind: 'jsx', entries: jsxEntries(ts, file, text) };
    } catch (error) {
      record = { kind: 'warning', warning: error.message };
    }
    records[file] = updatedRecords[file] = record;
    if (index % 32 === 31) await yieldControl();
  }

  const entries = [], warnings = [], components = new Map(), locales = new Map();
  for (const file of Object.keys(records).sort()) {
    const record = records[file];
    if (!record) continue;
    if (record.kind === 'warning') warnings.push({ file, reason: record.warning });
    else if (record.kind === 'locale') locales.set(record.locale, new Map(record.dictionary));
    else if (record.kind === 'svelte') components.set(file, {
      file, constants: new Map(record.constants), props: new Map(record.props), imports: new Map(record.imports),
      translators: new Set(record.translators),
      elements: record.elements.map(element => ({ ...element, shadowed: new Set(element.shadowed) }))
    });
  }
  const dictionaries = [locales.get('en') ?? new Map(), ...[...locales].filter(([locale]) => locale !== 'en').map(([, values]) => values)];
  const localesChanged = sources.some(({ path }) => isUiLocale(path));
  // Retired locale records have no entries of their own, so the caller supplies
  // their paths along with other removals via a null cached record.
  const dirty = file => Object.hasOwn(updatedRecords, file) || cachedRecords[file] === null;
  const refreshLabels = localesChanged || Object.keys(cachedRecords).some(path => isUiLocale(path) && dirty(path));
  const affected = file => {
    if (!records[file] || dirty(file)) return true;
    const component = components.get(file);
    return component && (refreshLabels && component.translators.size ||
      [...component.imports.values()].some(target => target && (dirty(target) || refreshLabels && components.get(target)?.translators.size)));
  };
  entries.push(...cachedEntries.filter(entry => !affected(entry.file)));
  for (const record of Object.values(updatedRecords)) if (record.kind === 'jsx') entries.push(...record.entries);
  for (const [index, component] of [...components.values()].entries()) {
    check();
    if (!affected(component.file)) continue;
    for (const element of component.elements) {
      const { node, shadowed, line } = element;
      if (node.type === 'Component') {
        const path = shadowed.has(node.name) ? undefined : component.imports.get(node.name);
        const target = path ? components.get(path) : undefined;
        if (!target?.props.size) continue;
        const values = new Map();
        const resolve = resolver(component, shadowed, dictionaries[0]);
        for (const prop of target.props.values()) {
          const attr = attribute(node, prop);
          if (attr === missing || attr === unknown) continue;
          const value = attributeValue(attr, resolve);
          if (value !== unknown && value !== undefined) values.set(prop, value);
        }
        if (!values.size) continue;
        for (const child of target.elements) {
          if (child.node.type !== 'RegularElement' || attribute(child.node, 'id') === missing) continue;
          const used = new Set();
          // Only link the usage when the target's ID expression reads a passed prop.
          const id = attributeValue(attribute(child.node, 'id'), resolver(target, child.shadowed, dictionaries[0], values, used));
          if (!used.size || id === undefined) continue;
          const entry = svelteEntry(target, child, dictionaries, { file: component.file, line }, values);
          if (entry) entries.push(entry);
        }
      } else if (node.type === 'RegularElement' || node.type === 'SvelteElement') {
        const entry = svelteEntry(component, element, dictionaries);
        if (entry) entries.push(entry);
      }
    }
    if (index % 32 === 31) await yieldControl();
  }
  check();
  entries.sort((a, b) => (a.file < b.file ? -1 : a.file > b.file ? 1 : 0) || a.line - b.line);
  return { entries, warnings, updatedRecords };
}

export async function extractUiIndex(sources, isCurrent, yieldControl) {
  const { entries, warnings } = await updateUiIndex(sources, {}, [], isCurrent, yieldControl);
  return { entries, warnings };
}
