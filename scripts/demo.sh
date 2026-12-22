#!/usr/bin/env sh
set -eu

curl --request POST http://127.0.0.1:3000/course-images/upload-ticket \
  --header 'Content-Type: application/json' \
  --data '{"course_id":"rust-101","learner_id":"learner-7","filename":"ownership-map.png","content_type":"image/png","bytes":120000,"submitted_at_epoch":1767225540,"deadline_epoch":1767225600,"grace_seconds":300}'

# PUT the image bytes to upload_url, then pass object_key to the variant endpoint.
