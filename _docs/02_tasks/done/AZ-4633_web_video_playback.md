# The web app plays videos

**Task**: AZ-4633_web_video_playback
**Complexity**: 2 points
**Component**: 16 web_app
**Tracker**: AZ-4633
**Epic**: AZ-3632 (E-26)

## Problem

The server converts videos to MP4, but the viewer showed only the poster frame. Owner, 2026-12-14: videos must play.

## Behaviour (AC-82)

- The viewer has a video player with controls and the poster.
- It plays `GET /api/v1/nodes/{id}/transcode` (range requests). When that fails, it plays the original only if the
  original is MP4 or WebM (AC-47).
- When neither plays, it says the video may still be converting and keeps the download.

## Known limit

A `.mov` that already is H.264, at most 1920x1080 and 10 Mbit/s, with its index at the front, gets no MP4 of its own
(`media-shared` counts the MP4 family as compliant), and its original is not MP4 by media type: it is download only.
Camera recordings keep the index at the end, so they are remuxed and play. Share-link pages have no player.

Owner, 2026-12-14: an iPhone video (43 MB `.mov`) plays on drive.zxsanny.com.
