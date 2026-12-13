(variable_declarator name: (identifier) @def.function value: [(arrow_function) (function_expression)])
(function_declaration name: (identifier) @def.function)
(method_definition name: (property_identifier) @def.function)
(variable_declarator name: (identifier) @def.variable)
(formal_parameters (identifier) @def.parameter)
(arrow_function parameter: (identifier) @def.parameter)
(class_declaration name: (identifier) @def.type)
(field_definition property: (property_identifier) @def.field)
(pair key: (property_identifier) @def.field)
(labeled_statement label: (statement_identifier) @def.label)
[(identifier) (property_identifier) (shorthand_property_identifier) (shorthand_property_identifier_pattern) (statement_identifier)] @name
(string_fragment) @text.string
(comment) @text.comment
(import_statement source: (string (string_fragment) @import))
(export_statement source: (string (string_fragment) @import))

; Names bound by a library (non-relative) import: members reached through them are not renamed.
(import_statement
  (import_clause
    [(identifier) @external
     (namespace_import (identifier) @external)
     (named_imports (import_specifier alias: (identifier) @external))
     (named_imports (import_specifier !alias name: (identifier) @external))])
  source: (string (string_fragment) @external.from)
  (#not-match? @external.from "^\\."))
