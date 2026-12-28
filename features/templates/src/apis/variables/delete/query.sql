delete from template_variables where tenant_id = $1 and id = $2 returning id, name, type as kind, test_value
