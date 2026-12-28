insert into record_attachments (tenant_id, record_table, record_id, attachment_id, created_by)
select $1, $2, $3, id, $5 from attachments where tenant_id = $1 and id = $4 and status = 'uploaded' and (owner_id = $5 or $6)
returning id, record_table as table_name, record_id, attachment_id
