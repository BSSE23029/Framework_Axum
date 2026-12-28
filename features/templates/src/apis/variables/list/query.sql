select id, name, type as kind, test_value from template_variables where tenant_id = $1 order by name
