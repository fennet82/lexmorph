(function_declaration name: (identifier) @def.function)
(function_declaration name: (dot_index_expression field: (identifier) @def.function))
(function_declaration name: (method_index_expression method: (identifier) @def.function))
(parameters name: (identifier) @def.parameter)
(assignment_statement (variable_list name: (identifier) @def.variable))
(field name: (identifier) @def.field)
((function_call name: (identifier) @_r arguments: (arguments (string content: (string_content) @import)))
  (#eq? @_r "require"))
(identifier) @name
(comment content: (comment_content) @text.comment)
(string_content) @text.string
