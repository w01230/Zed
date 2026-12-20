(preproc_def
  "#define" @context
  name: (_) @name) @item

(preproc_function_def
  "#define" @context
  name: (_) @name
  parameters: (preproc_params
    "(" @context
    ")" @context)) @item

(namespace_definition
  "inline"? @context
  "namespace" @context
  name: (_) @name) @item

(type_definition
  "typedef" @context
  declarator: (_) @name) @item

(struct_specifier
  "struct" @context
  name: (_) @name
  body: (field_declaration_list)) @item

(struct_specifier
  "struct" @name
  !name
  body: (field_declaration_list)) @item

(class_specifier
  "class" @context
  name: (_) @name
  body: (field_declaration_list)) @item

(class_specifier
  "class" @name
  !name
  body: (field_declaration_list)) @item

(enum_specifier
  "enum" @context
  [
    "class"
    "struct"
  ]? @context
  name: (_) @name
  body: (enumerator_list)) @item

(enum_specifier
  "enum" @name
  !name
  body: (enumerator_list)) @item

(union_specifier
  "union" @context
  name: (_) @name
  body: (field_declaration_list)) @item

(union_specifier
  "union" @name
  !name
  body: (field_declaration_list)) @item

(enumerator
  name: (_) @name) @item

(concept_definition
  "concept" @context
  name: (_) @name) @item

(declaration
  [
    (storage_class_specifier)
    (type_qualifier)
  ]* @context
  type: (_) @context
  declarator: [
    ; The declaration may define multiple variables, using @item on the
    ; declarator so that they get distinct ranges.
    (init_declarator
      declarator: [
        (identifier) @name
        (pointer_declarator
          "*" @context
          declarator: (identifier) @name)
        (pointer_declarator
          "*" @context
          declarator: (pointer_declarator
            "*" @context
            declarator: (identifier) @name))
        (reference_declarator
          [
            "&"
            "&&"
          ] @context
          (identifier) @name)
        (array_declarator
          declarator: (identifier) @name)
        (array_declarator
          declarator: (pointer_declarator
            "*" @context
            declarator: (identifier) @name))
      ]) @item
    (identifier) @item @name
    (pointer_declarator
      "*" @context
      declarator: (identifier) @name) @item
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (identifier) @name)) @item
    (array_declarator
      declarator: (identifier) @name) @item
    (array_declarator
      declarator: (pointer_declarator
        "*" @context
        declarator: (identifier) @name)) @item
  ])

(function_definition
  [
    (storage_class_specifier)
    (type_qualifier)
  ]* @context
  type: (_)? @context
  declarator: [
    (function_declarator
      declarator: (_) @name
      parameters: (parameter_list
        "(" @context
        ")" @context))
    (pointer_declarator
      "*" @context
      declarator: (function_declarator
        declarator: (_) @name
        parameters: (parameter_list
          "(" @context
          ")" @context)))
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (function_declarator
          declarator: (_) @name
          parameters: (parameter_list
            "(" @context
            ")" @context))))
    (reference_declarator
      [
        "&"
        "&&"
      ] @context
      (function_declarator
        declarator: (_) @name
        parameters: (parameter_list
          "(" @context
          ")" @context)))
  ]
  (type_qualifier)? @context) @item

(declaration
  [
    (storage_class_specifier)
    (type_qualifier)
  ]* @context
  type: (_)? @context
  declarator: [
    (field_identifier) @name
    (pointer_declarator
      "*" @context
      declarator: (field_identifier) @name)
    (function_declarator
      declarator: (_) @name
      parameters: (parameter_list
        "(" @context
        ")" @context))
    (pointer_declarator
      "*" @context
      declarator: (function_declarator
        declarator: (_) @name
        parameters: (parameter_list
          "(" @context
          ")" @context)))
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (function_declarator
          declarator: (_) @name
          parameters: (parameter_list
            "(" @context
            ")" @context))))
    (reference_declarator
      [
        "&"
        "&&"
      ] @context
      (function_declarator
        declarator: (_) @name
        parameters: (parameter_list
          "(" @context
          ")" @context)))
  ]
  (type_qualifier)? @context) @item

(field_declaration
  [
    (storage_class_specifier)
    (type_qualifier)
  ]* @context
  type: (_) @context
  declarator: [
    (field_identifier) @name
    (pointer_declarator
      "*" @context
      declarator: (field_identifier) @name)
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (field_identifier) @name))
    (array_declarator
      declarator: (field_identifier) @name)
    (array_declarator
      declarator: (array_declarator
        declarator: (field_identifier) @name))
    (array_declarator
      declarator: (pointer_declarator
        "*" @context
        declarator: (field_identifier) @name))
    (pointer_declarator
      "*" @context
      declarator: (array_declarator
        declarator: (field_identifier) @name))
    (function_declarator
      declarator: (parenthesized_declarator
        (pointer_declarator
          "*" @context
          declarator: (field_identifier) @name))
      parameters: (parameter_list
        "(" @context
        ")" @context))
    (function_declarator
      declarator: [
        (field_identifier)
        (destructor_name)
        (operator_name)
        (qualified_identifier)
        (template_method)
        (template_function)
      ] @name
      parameters: (parameter_list
        "(" @context
        ")" @context))
    (pointer_declarator
      "*" @context
      declarator: (function_declarator
        declarator: (_) @name
        parameters: (parameter_list
          "(" @context
          ")" @context)))
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (function_declarator
          declarator: (_) @name
          parameters: (parameter_list
            "(" @context
            ")" @context))))
    (reference_declarator
      [
        "&"
        "&&"
      ] @context
      (function_declarator
        declarator: (_) @name
        parameters: (parameter_list
          "(" @context
          ")" @context)))
    ; Fields declarations may define multiple fields, and so @item is on the
    ; declarator so they each get distinct ranges.
  ] @item
  (type_qualifier)? @context)

(comment) @annotation
