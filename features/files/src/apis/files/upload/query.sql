update attachments set status = $3, size_bytes = $4, uploaded_at = now() where tenant_id = $2 and id = $1
