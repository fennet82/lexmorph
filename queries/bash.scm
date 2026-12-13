(function_definition name: (word) @def.function)
(variable_assignment name: (variable_name) @def.variable)
(command name: (command_name (word) @name))
((command name: (command_name (word) @_c) argument: (_) @import) (#any-of? @_c "source" "."))
(variable_name) @name
(comment) @text.comment
(string_content) @text.string
(raw_string) @text.string
(variable_assignment value: (word) @text.string)
