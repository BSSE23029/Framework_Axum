select id, storage, object_key, file_name, content_type, status, owner_id from attachments where tenant_id = $1 and id = $2
