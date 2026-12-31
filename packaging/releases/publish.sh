#!/usr/bin/env bash
# Đăng bộ cài lên trang Releases. Chạy trong workflow "Ra bản cài", không chạy tay.
#
#   publish.sh check              số bản dùng được, có file ghi chú, và phần được chọn chưa đăng lần nào
#   publish.sh publish <thư mục>  tạo release từ commit đang chạy, hoặc thêm file vào release đã có của đúng commit đó
#
# Biến: TAG (v0.1.0-14), GITHUB_REPOSITORY, GITHUB_REF, GITHUB_SHA, GH_TOKEN; `check` cần thêm WINDOWS, LINUX (true, false).
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
die() { echo "$*" >&2; exit 1; }
[[ $TAG =~ ^v([0-9]+\.[0-9]+\.[0-9]+-[1-9][0-9]*)$ ]] || die "Số bản không đúng: $TAG"
version=${BASH_REMATCH[1]} notes=$here/${BASH_REMATCH[1]}.md
[[ -s $notes ]] || die "Thiếu ghi chú phát hành: packaging/releases/$version.md"

# Mỗi số bản chỉ thuộc một commit: người đã tải bản 14 không gặp một bản 14 khác.
refs=$(gh api "repos/$GITHUB_REPOSITORY/git/matching-refs/tags/$TAG" --jq ".[] | select(.ref == \"refs/tags/$TAG\") | .object.sha")
[[ -z $refs || $refs == "$GITHUB_SHA" ]] ||
    die "$TAG đã phát hành từ commit $refs. Tăng số bản, hoặc bấm chạy lại từ đúng tag $TAG."

case ${1:-} in
check)
    [[ $GITHUB_REF == refs/heads/main || $GITHUB_REF == "refs/tags/$TAG" ]] || die "Chỉ ra bản từ main hoặc từ tag $TAG"
    [[ $WINDOWS == true || $LINUX == true ]] || die "Chưa chọn Windows hay Linux"
    # GitHub từ chối file trùng tên sau khi đã dựng xong, nên hỏi trước
    if [[ -n $refs ]]; then
        have=$(gh release view "$TAG" --repo "$GITHUB_REPOSITORY" --json assets --jq '.assets[].name')
        [[ $WINDOWS != true || $have != *.exe* ]] || die "$TAG đã có bộ cài Windows: bỏ chọn Windows"
        [[ $LINUX != true || ( $have != *.rpm* && $have != *.AppImage* ) ]] || die "$TAG đã có gói Linux: bỏ chọn Linux"
    fi
    echo "$TAG dùng được"
    ;;
publish)
    cd "${2:?thiếu thư mục}"
    shopt -s nullglob nocaseglob
    # App thử gõ đi cùng gói Linux, không phải bộ cài
    files=(zbook-"$version"*.exe zbook-"$version"*.appimage zbook-"$version"*.rpm)
    ((${#files[@]})) || die "Không có file nào của $version trong $2"
    if ! gh release view "$TAG" --repo "$GITHUB_REPOSITORY" >/dev/null 2>&1; then
        gh release create "$TAG" --repo "$GITHUB_REPOSITORY" --target "$GITHUB_SHA" --title "Zbook $version" \
            --notes-file "$notes" "${files[@]}"
    else
        # Không ghi đè: file đã đăng thì giữ nguyên
        gh release upload "$TAG" --repo "$GITHUB_REPOSITORY" "${files[@]}"
    fi
    sha256sum "${files[@]}" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
    ;;
*) sed -n '2,7p' "$0" | cut -c3-; exit 2 ;;
esac
