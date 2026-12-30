import { parse } from 'svelte/compiler';
import ts from 'typescript';

export const PROJECT_INDEX_VERSION = 4;
export const PROJECT_INDEX_PURPOSE = 'Navigate source exports, elements, and stylesheets.';
export const isProjectIndexSource = file => /\.(?:svelte|css|rs|[cm]?[jt]sx?)$/.test(file);

const visibleAttributes = new Set([
  'title', 'aria-label', 'ariaLabel', 'alt', 'placeholder', 'label', 'description', 'closeLabel',
  'emptyLabel', 'loadingLabel', 'data-tip', 'tooltip'
]);
const inertTags = new Set(['code', 'pre', 'kbd', 'samp', 'script', 'style']);
const readable = text => /[A-Za-z]{2}/.test(text);
const copyFields = new Set(['label', 'title', 'tooltip', 'placeholder', 'description', 'desc', 'groupLabel', 'errorMsg']);
const errorFields = /^(?:error(?:Text|Message|Msg)?|loadError|saveError|fetchError|connectError|testError|formError|validationError|statusMessage)$/i;

function relativeImport(file, specifier) {
  const parts = file.split('/').slice(0, -1);
  for (const part of specifier.split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') {
      if (!parts.length) return undefined;
      parts.pop();
    } else parts.push(part);
  }
  return parts.join('/');
}

// Source evidence only. Never evaluate expressions or infer a runtime cascade.
export async function extractProjectIndex(sources, yieldControl) {
  const elements = [];
  const stylesheets = [];
  const imports = [];
  const warnings = [];
  const symbols = [];
  const localization = { literals: [], references: [], configuredText: [], nativeMessages: [], messages: [] };
  const files = sources.map(source => source.path);
  function location(source, file, offset) {
    const before = source.slice(0, offset);
    return { file, line: before.split('\n').length, column: offset - before.lastIndexOf('\n') };
  }
  function visit(node, fn, ancestors = []) {
    if (!node || typeof node !== 'object') return;
    if (Array.isArray(node)) { for (const child of node) visit(child, fn, ancestors); return; }
    fn(node, ancestors);
    for (const [key, child] of Object.entries(node)) {
      if (key !== 'parent' && child && typeof child === 'object') visit(child, fn, [...ancestors, node]);
    }
  }
  function attribute(attr, source) {
    if (attr.value === true) return { kind: 'boolean', value: true };
    const chunks = Array.isArray(attr.value) ? attr.value : [attr.value];
    if (chunks.every(chunk => chunk?.type === 'Text')) {
      return { kind: 'static', value: chunks.map(chunk => chunk.data).join('') };
    }
    return { kind: 'expression', expression: source.slice(attr.start, attr.end),
      pattern: chunks.map(chunk => chunk?.type === 'Text' ? chunk.data : '${' +
        (chunk?.expression ? source.slice(chunk.expression.start, chunk.expression.end) : '?') + '}').join(''),
      resolved: false };
  }
  function stylesheet(ast, source, file, adjustment = 0, scope = 'global') {
    const rules = [];
    visit(ast, (node, ancestors) => {
      if (node.type !== 'Rule' && node.type !== 'Atrule') return;
      const block = node.block;
      const declarations = (block?.children ?? []).filter(item => item.type === 'Declaration').map(item => ({
        property: item.property, value: item.value,
        ...location(source, file, Math.max(0, item.start - adjustment))
      }));
      rules.push({ kind: node.type === 'Rule' ? 'selector' : 'at-rule',
        selector: node.type === 'Rule' ? source.slice(node.prelude.start - adjustment, node.prelude.end - adjustment) : undefined,
        name: node.type === 'Atrule' ? node.name : undefined,
        prelude: node.type === 'Atrule' ? node.prelude : undefined,
        context: ancestors.filter(item => item.type === 'Atrule').map(item => ({ name: item.name, prelude: item.prelude })),
        ...location(source, file, Math.max(0, node.start - adjustment)), declarations });
    });
    const references = [...source.matchAll(/@(import|reference)\s+(?:url\(\s*)?["']([^"']+)["']/g)]
      .map(match => ({ kind: match[1], specifier: match[2], ...location(source, file, match.index) }));
    stylesheets.push({ file, scope, rules, references });
  }
  for (const { path: file, text, warning } of sources) {
    if (yieldControl) await yieldControl();
    if (warning) {
      warnings.push({ file, reason: warning });
      continue;
    }
    const bomOffset = Number(text.startsWith('\uFEFF'));
    const source = text.slice(bomOffset);
    if (/\.(?:svelte|[cm]?[jt]sx?)$/.test(file)) {
      for (const match of source.matchAll(/(?:\$(?:_|t|format|tFallback|uiText(?:Store)*)|\b(?:tWithFallback|uiMessage|translate))\(\s*(['"])([^'"\r\n]+)\1/g)) {
        localization.references.push({ ...location(source, file, match.index), key: match[2] });
      }
    }
    if (file.endsWith('.rs')) {
      for (const match of source.matchAll(/(?:Err\(|ok_or\(|format!\(\s*|warnings\.push\(\s*|\|_\|\s*)"([^"\r\n]+)"/g)) {
        if (readable(match[1]) && /\s/.test(match[1])) {
          localization.nativeMessages.push({ ...location(source, file, match.index), value: match[1] });
        }
      }
    }
    function indexConfiguredText(script, offset = 0, context = 'script') {
      const ast = ts.createSourceFile(file.endsWith('.svelte') ? file + '.ts' : file, script, ts.ScriptTarget.Latest, true);
      function record(node, target, name, kind) {
        if (!node) return;
        if (ts.isConditionalExpression(node)) {
          record(node.whenTrue, target, name, kind);
          record(node.whenFalse, target, name, kind);
          return;
        }
        if (ts.isBinaryExpression(node) && [ts.SyntaxKind.BarBarToken, ts.SyntaxKind.QuestionQuestionToken].includes(node.operatorToken.kind)) {
          record(node.right, target, name, kind);
          return;
        }
        const value = ts.isStringLiteralLike(node) ? node.text : ts.isTemplateExpression(node)
          ? node.head.text + node.templateSpans.map((span, i) => `{value${i + 1}}` + span.literal.text).join('') : '';
        if (!readable(value.replace(/\{value\d+\}/g, ''))) return;
        const start = offset + node.getStart(ast);
        target.push({ ...location(source, file, start), name, kind, context, value,
          start: bomOffset + start, end: bomOffset + offset + node.end,
          ...(ts.isTemplateExpression(node) && { values: node.templateSpans.map(span => span.expression.getText(ast)) }) });
      }
      function inspect(node) {
        if (ts.isPropertyAssignment(node) && (ts.isIdentifier(node.name) || ts.isStringLiteral(node.name)) && copyFields.has(node.name.text)) {
          record(node.initializer, localization.configuredText, node.name.text, 'property');
        }
        if (ts.isReturnStatement(node)) {
          for (let parent = node.parent; parent; parent = parent.parent) {
            if (!ts.isFunctionLike(parent)) continue;
            const name = (parent.name ?? parent.parent?.name)?.getText(ast) ?? '';
            if (/^(?:validate\w*|get(?:PrimaryLabel|StatusMessage|ItemsInfo)|format\w*Error)$/.test(name)) {
              record(node.expression, localization.messages, name, 'display-return');
            }
            break;
          }
        }
        if (ts.isCallExpression(node)) {
          const call = node.expression.getText(ast);
          if (/^(?:(?:window\.)?(?:alert|confirm)|toast\.(?:error|warn|success|info))$/.test(call)) {
            record(node.arguments[0], localization.messages, call, 'notification');
          } else if (/^(?:showSnackbar|snackbarStore\.show|showMessageToast)$/.test(call) && node.arguments[0] && ts.isObjectLiteralExpression(node.arguments[0])) {
            for (const property of node.arguments[0].properties) {
              if (ts.isPropertyAssignment(property) && (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name)) &&
                  ['message', 'actionLabel', ...(call === 'showMessageToast' ? ['details', 'title'] : [])].includes(property.name.text)) {
                record(property.initializer, localization.messages, property.name.text, 'notification');
              }
            }
          }
        }
        if (ts.isNewExpression(node) && /^(?:Error|TypeError|RangeError)$/.test(node.expression.getText(ast))) {
          record(node.arguments?.[0], localization.messages, node.expression.getText(ast), 'error');
        }
        if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken &&
            ts.isIdentifier(node.left) && errorFields.test(node.left.text)) {
          record(node.right, localization.messages, node.left.text, 'error-state');
        }
        ts.forEachChild(node, inspect);
      }
      inspect(ast);
    }
    if (/\.[cm]?[jt]sx?$/.test(file)) indexConfiguredText(source);
    if (/\.(?:ts|svelte)$/.test(file)) {
      const lines = source.split('\n');
      lines.forEach((line, index) => {
        const match = line.match(/export\s+(async\s+)?function\s+(\w+)|export\s+const\s+(\w+)/);
        if (match) symbols.push({ file, line: index + 1, name: match[2] || match[3] });
      });
    }
    if (file.endsWith('.css')) {
      try { stylesheet(parse(`<style>${source}</style>`, { modern: true }).css, source, file, 7); }
      catch { stylesheets.push({ file, scope: 'global', parsed: false, references: [...source.matchAll(/@(import|reference)\s+(?:url\(\s*)?["']([^"']+)["']/g)].map(match => ({ kind: match[1], specifier: match[2], ...location(source, file, match.index) })) }); warnings.push({ file, reason: 'PROJECT_INDEX_PARSE_ERROR' }); }
      continue;
    }
    if (!file.endsWith('.svelte')) {
      // Import edges in scripts are navigation hints, not a JS dependency graph.
      for (const match of source.matchAll(/\bimport\s+(?:[^;\n]*?\s+from\s+)?["']([^"']+\.css(?:\?[^"']*)?)["']/g)) {
        imports.push({ ...location(source, file, match.index), specifier: match[1], kind: 'stylesheet' });
      }
      continue;
    }
    try {
      const ast = parse(source, { modern: true });
      const componentImports = new Map();
      for (const script of [ast.instance, ast.module]) {
        if (script) indexConfiguredText(source.slice(script.content.start, script.content.end), script.content.start,
          script === ast.module ? 'module' : 'instance');
        for (const statement of script?.content?.body ?? []) {
          if (statement.type !== 'ImportDeclaration') continue;
          const specifier = statement.source.value;
          imports.push({ ...location(source, file, statement.start), specifier, kind: specifier.includes('.css') ? 'stylesheet' : 'module' });
          for (const item of statement.specifiers) componentImports.set(item.local.name, specifier);
        }
      }
      const isElement = node => ['RegularElement', 'Component', 'SvelteComponent', 'SvelteElement', 'SlotElement'].includes(node.type);
      function indexMixed(nodes, tag, attr) {
        if (nodes.length < 2 || !nodes.some(node => node.type === 'ExpressionTag') ||
            !nodes.every(node => node.type === 'Text' || node.type === 'ExpressionTag')) return;
        const text = nodes.filter(node => node.type === 'Text').map(node => node.data).join(' ');
        if (!readable(text)) return;
        const values = [];
        const value = nodes.map(node => {
          if (node.type === 'Text') return node.data;
          const expression = source.slice(node.expression.start, node.expression.end);
          values.push(expression);
          return '{value' + values.length + '}';
        }).join('');
        if (values.some(expression => /\b(?:uiMessage|translate)\s*\(|\$(?:_|t|uiText|tFallback)\s*\(/.test(expression))) return;
        const start = attr?.start ?? nodes[0].start;
        const end = attr?.end ?? nodes.at(-1).end;
        localization.literals.push({ ...location(source, file, start), kind: attr ? 'mixed-attribute' : 'mixed-text',
          tag, name: attr?.name, start: bomOffset + start, end: bomOffset + end, value, values });
      }
      function indexExpression(node, tag, name) {
        if (!node) return;
        if (node.type === 'ConditionalExpression') {
          indexExpression(node.consequent, tag, name);
          indexExpression(node.alternate, tag, name);
          return;
        }
        if (node.type === 'LogicalExpression' && ['||', '??'].includes(node.operator)) {
          indexExpression(node.right, tag, name);
          return;
        }
        const value = node.type === 'Literal' ? node.value : node.type === 'TemplateLiteral'
          ? node.quasis.map((part, i) => (i ? `{value${i}}` : '') + part.value.cooked).join('') : null;
        if (typeof value !== 'string' || !readable(value.replace(/\{value\d+\}/g, ''))) return;
        localization.literals.push({ ...location(source, file, node.start), kind: 'expression', tag, name, value,
          start: bomOffset + node.start, end: bomOffset + node.end,
          ...(node.type === 'TemplateLiteral' && { values: node.expressions.map(expression => source.slice(expression.start, expression.end)) }) });
      }
      visit(ast.fragment, (node, ancestors) => {
        const element = ancestors.at(-2);
        if (node.type === 'Fragment' && !ancestors.some(ancestor => inertTags.has(ancestor.name))) {
          let group = [];
          for (const child of node.nodes) {
            if (child.type === 'Text' || child.type === 'ExpressionTag') {
              group.push(child);
            } else {
              indexMixed(group, ancestors.findLast(isElement)?.name);
              group = [];
            }
          }
          indexMixed(group, ancestors.findLast(isElement)?.name);
        }
        if (node.type === 'ExpressionTag' && ancestors.at(-1)?.type === 'Fragment' &&
            !ancestors.some(ancestor => inertTags.has(ancestor.name))) {
          indexExpression(node.expression, ancestors.findLast(isElement)?.name);
        }
        if (node.type === 'Text' && element && ![...ancestors].some(ancestor => inertTags.has(ancestor.name))) {
          const fragment = ancestors.at(-1);
          if (fragment.type === 'Fragment' && !fragment.nodes.some(child => child.type === 'ExpressionTag')) {
            const raw = source.slice(node.start, node.end);
            const value = node.data.trim().replace(/\s+/g, ' ');
            if (readable(value)) {
              localization.literals.push({ ...location(source, file, node.start), kind: 'text',
                tag: element.name, explicitValue: element.attributes?.some(attr => attr.type === 'Attribute' && attr.name === 'value'),
                start: bomOffset + node.start + raw.length - raw.trimStart().length,
                end: bomOffset + node.start + raw.trimEnd().length, value });
            }
          }
        }
        if (!isElement(node)) return;
        const attributes = {};
        const directives = [];
        for (const attr of node.attributes ?? []) {
          if (attr.type === 'Attribute') {
            const values = Array.isArray(attr.value) ? attr.value : [attr.value];
            if (visibleAttributes.has(attr.name) && values.length === 1 && values[0]?.type === 'Text' && readable(values[0].data)) {
              localization.literals.push({ ...location(source, file, attr.start), kind: 'attribute', tag: node.name,
                name: attr.name, start: bomOffset + attr.start, end: bomOffset + attr.end, value: values[0].data });
            }
            if (visibleAttributes.has(attr.name) && values.length === 1 && values[0]?.type === 'ExpressionTag') {
              indexExpression(values[0].expression, node.name, attr.name);
            }
            if (visibleAttributes.has(attr.name) && values.length > 1) {
              indexMixed(values, node.name, attr);
            }
            // Avoid serializing form values or unrelated application data.
            if (['id', 'class', 'role', 'for', 'type', 'title', 'placeholder', 'style', 'aria-label', 'aria-labelledby', 'aria-describedby'].includes(attr.name))
              attributes[attr.name] = attribute(attr, source);
          } else if (['ClassDirective', 'StyleDirective', 'SpreadAttribute'].includes(attr.type)) {
            directives.push({ kind: attr.type, source: source.slice(attr.start, attr.end), resolved: false });
          }
        }
        const parent = [...ancestors].reverse().find(isElement);
        const pos = location(source, file, node.start);
        const component = node.type === 'Component' || node.type === 'SvelteComponent';
        const specifier = componentImports.get(node.name);
        const resolvedFile = specifier?.startsWith('.') ? relativeImport(file, specifier)
          : specifier?.startsWith('$lib/') ? `src/lib/${specifier.slice(5)}` : undefined;
        const text = ['label', 'button', 'option', 'legend'].includes(node.name)
          ? (node.fragment?.nodes ?? []).filter(child => child.type === 'Text').map(child => child.data).join('').trim() : undefined;
        elements.push({ key: `${file}:${node.start}`, ...pos, kind: component ? 'component' : 'element',
          tag: node.name, sourceParent: parent ? `${file}:${parent.start}` : null,
          ancestryKind: 'lexical-source-only', componentSource: resolvedFile,
          componentSpecifier: specifier, attributes, directives, text: text || undefined,
          labelKeys: [...source.slice(node.start, source.indexOf('>', node.start) + 1).matchAll(/\$?t\(\s*['"]([^'"]+)['"]/g)].map(match => match[1]) });
      });
      if (ast.css) stylesheet(ast.css, source, file, 0, 'svelte-scoped');
    } catch { warnings.push({ file, reason: 'PROJECT_INDEX_PARSE_ERROR' }); }
  }
  // Resolve only direct, unambiguous id prop forwarding. Other expressions stay explicit.
  const byFile = new Map();
  for (const item of elements) {
    if (!byFile.has(item.file)) byFile.set(item.file, []);
    byFile.get(item.file).push(item);
  }
  for (const item of elements.filter(item => item.kind === 'component' && item.componentSource)) {
    item.renderTargets = (byFile.get(item.componentSource) ?? [])
      .filter(target => target.kind === 'element' && target.attributes.id?.pattern === '${id}')
      .map(target => ({ key: target.key, file: target.file, line: target.line, tag: target.tag,
        id: item.attributes.id, resolution: 'direct-id-prop-only; verify conditional rendering' }));
  }
  return { scannedFiles: files, symbols, elements, stylesheets, imports, warnings, localization };
}
