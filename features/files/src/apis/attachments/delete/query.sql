delete from record_attachments where tenant_id = $1 and id = $2 returning id
