(variable_declarator name: (identifier) @def.function value: [(arrow_function) (function_expression)])
(function_declaration name: (identifier) @def.function)
(method_definition name: (property_identifier) @def.function)
(variable_declarator name: (identifier) @def.variable)
(required_parameter pattern: (identifier) @def.parameter)
(optional_parameter pattern: (identifier) @def.parameter)
(arrow_function parameter: (identifier) @def.parameter)
(interface_declaration name: (type_identifier) @def.type)
(class_declaration name: (type_identifier) @def.type)
(type_alias_declaration name: (type_identifier) @def.type)
(enum_declaration name: (identifier) @def.type)
(property_signature name: (property_identifier) @def.field)
(public_field_definition name: (property_identifier) @def.field)
(pair key: (property_identifier) @def.field)
(labeled_statement label: (statement_identifier) @def.label)
[(identifier) (property_identifier) (shorthand_property_identifier) (shorthand_property_identifier_pattern) (type_identifier) (statement_identifier)] @name
(string_fragment) @text.string
(comment) @text.comment
(import_statement source: (string (string_fragment) @import))
(export_statement source: (string (string_fragment) @import))
(call_expression function: (import) arguments: (arguments . (string (string_fragment) @import)))
(call_expression function: (identifier) @_f arguments: (arguments . (string (string_fragment) @import))
  (#eq? @_f "require"))
(call_expression function: (member_expression) @_f arguments: (arguments . (string (string_fragment) @import))
  (#match? @_f "^(require|jest|vi)\\."))
(new_expression constructor: (identifier) @_f arguments: (arguments . (string (string_fragment) @import))
  (#eq? @_f "URL") (#match? @import "^\\."))

; Names bound by a library (non-relative) import: members reached through them are not renamed.
(import_statement
  (import_clause
    [(identifier) @external
     (namespace_import (identifier) @external)
     (named_imports (import_specifier alias: (identifier) @external))
     (named_imports (import_specifier !alias name: (identifier) @external))])
  source: (string (string_fragment) @external.from)
  (#not-match? @external.from "^\\."))
; the library's own name for an aliased import
(import_statement
  (import_clause (named_imports (import_specifier name: (identifier) @external alias: (_))))
  source: (string (string_fragment) @external.from)
  (#not-match? @external.from "^\\."))
