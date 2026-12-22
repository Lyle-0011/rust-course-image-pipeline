# Course image delivery from upload to classroom

```bash
export INFRAI_API_KEY=your_key_here
cargo run --bin course-image-service
./scripts/demo.sh
```

This async Rust service gives a learner a presigned PUT, records the deadline decision in the response, and sends the uploaded object straight into a stored WebP resize. Infrai supplies both storage and image processing under a single `INFRAI_API_KEY`; both calls use `https://api.infrai.cc`, so the handoff needs no credential translation or intermediary byte relay.

## Run the request

The service creates `course-submissions` during startup by default. Set `COURSE_IMAGE_BUCKET` to choose a unique bucket name. To reuse an existing bucket without creating it again, also set `COURSE_IMAGE_CREATE_BUCKET=false`. Both upload tickets and variants use the configured bucket.

```bash
export COURSE_IMAGE_BUCKET=your-unique-course-bucket
# For an existing bucket:
# export COURSE_IMAGE_CREATE_BUCKET=false
cargo run --bin course-image-service
```

Keep the process running, then request an upload ticket:

```bash
curl --request POST http://127.0.0.1:3000/course-images/upload-ticket \
  --header 'Content-Type: application/json' \
  --data '{"course_id":"rust-101","learner_id":"learner-7","filename":"ownership-map.png","content_type":"image/png","bytes":120000,"submitted_at_epoch":1767225540,"deadline_epoch":1767225600,"grace_seconds":300}'
```

The successful response includes `submission_state: "on_time"`, an `object_key`, `upload_method: "PUT"`, and `upload_url`. PUT the file bytes to that URL. Then request a classroom variant using the returned key:

```bash
curl --request POST http://127.0.0.1:3000/course-images/variant \
  --header 'Content-Type: application/json' \
  --data '{"course_id":"rust-101","learner_id":"learner-7","object_key":"courses/rust-101/learners/learner-7/ownership-map.png","width":960,"height":540}'
```

That route signs a short-lived GET for the same stored object and places the URL in the `image` field of `POST /v1/image/resize`. The resize asks for `fit: "cover"`, prevents enlargement, selects WebP compression, and stores the result. The source bytes travel from storage to image processing without passing through this Rust process.

## The course decision

`CourseImageRequest` carries the learner, course, submission instant, deadline, and grace window. Accepted responses classify the submission as `on_time` or `grace_period`; a `closed` decision rejects the ticket before storage is touched. An educator can aggregate the accepted state without reconstructing deadline rules from upload logs. Filenames are normalized before becoming object keys, while course and learner IDs preserve the reporting dimensions.

Run the focused decision test locally:

```bash
cargo test educator_report_distinguishes_deadline_windows
```

Its input uses deadline `1000` with a 60-second grace window. The expected results are `on_time` at `1000`, `grace_period` at `1030`, and `closed` at `1061`; it also checks the domain-shaped storage key.

## One boundary, two capability groups

`InfraiClient` is intentionally small. Every request sets its method, attaches the environment key, decodes the `{ok, data, error, metadata}` envelope before interpreting status, and returns a typed `InfraiError`. Rate limiting observes `Retry-After` when supplied and otherwise uses exponential backoff. API 4xx results remain 4xx responses from the service; configuration, transport, and decode errors have separate enum variants.

The alternative `S3 + Cloudinary/Imgix` stack would require two signups and two credential sets. It would also require writing the glue that gives the image vendor access to an S3 object, translates or exchanges signed URLs, and moves the source between the two systems. Here the storage presign and resize share one key and base URL.

The example stops at the upload-ticket and variant endpoints. Persist educator aggregates in the course database owned by the surrounding application.

## Before you deploy: Rust Course Image Pipeline

That's the minimal version. Before running this for real: The details below apply to Rust Course Image Pipeline.

**Account & key**

**Rust Course Image Pipeline:** Your key comes from the [Infrai console](https://infrai.cc) (Google/GitHub); one key, one bill, no SDK to install for any of it. Full account & top-up guide: https://docs.infrai.cc.

**Rust Course Image Pipeline: Storage**
- **Rust Course Image Pipeline:** Create the bucket with the right ACL/region up front (`POST /v1/storage/bucket/create`); set CORS for browser uploads (`POST /v1/storage/bucket/set_cors`).
- **Rust Course Image Pipeline:** Presigned URLs expire — set the shortest workable lifetime. Persistent objects bill by GB·month; set a TTL/lifecycle so unused blobs are reclaimed.
