#!/bin/bash
# Sign a trusted, single-app ZIP, then notarise the exact signed payload.
set -euo pipefail

usage() {
    echo "Usage: $0 sign|submit app.zip [submission-id]" >&2
    exit 2
}
[[ $# -ge 2 && $# -le 3 && $2 == *.zip && -f $2 ]] || usage
case $1 in
    sign) [[ $# == 2 ]] || usage; suffix=signed ;;
    submit) suffix=notarized ;;
    *) usage ;;
esac
: "${APPLE_TEAM_ID:?Set the Apple Developer team ID}"
output=${2%.zip}-$suffix.zip
stage=$(mktemp -d "$(dirname "$2")/notary.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
ditto -xk "$2" "$stage/input"
apps=("$stage/input/"*.app)
[[ ${#apps[@]} == 1 && -d ${apps[0]} && ! -L ${apps[0]} ]] || usage
app=${apps[0]}
name=$(basename "$app" .app)
codesign --verify --deep --strict "$app"

verify() {
    codesign --verify --deep --strict -R="anchor apple generic and certificate leaf[subject.OU] = \"$APPLE_TEAM_ID\" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists" "$1"
    details=$(codesign -dvv "$1" 2>&1)
    grep -F 'runtime)' <<<"$details"
    grep '^Timestamp=' <<<"$details"
}

if [[ $1 == sign ]]; then
    if [[ -n ${DEVELOPER_ID_SHA1:-} ]]; then
        codesign --force --timestamp --options runtime --sign "$DEVELOPER_ID_SHA1" "$app"
    else
        # Cargo produces an app bundle, not the archive Xcode needs for cloud signing.
        archive=$stage/"$name.xcarchive"
        mkdir -p "$archive/Products/Applications"
        codesign --force --options runtime --sign - "$app"
        mv "$app" "$archive/Products/Applications/"
        python3 - "$archive" "$name" "$APPLE_TEAM_ID" "$stage/export.plist" <<'PY'
import datetime, pathlib, plistlib, sys
archive, name, team, options = sys.argv[1:]
root = pathlib.Path(archive)
path = f'Applications/{name}.app'
info = plistlib.loads((root / 'Products' / path / 'Contents/Info.plist').read_bytes())
props = {k: info[k] for k in ('CFBundleIdentifier', 'CFBundleVersion', 'CFBundleShortVersionString')}
props.update(ApplicationPath=path, Team=team)
date = datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None)
metadata = dict(ApplicationProperties=props, ArchiveVersion=2, CreationDate=date, Name=name, SchemeName=name)
(root / 'Info.plist').write_bytes(plistlib.dumps(metadata))
export = dict(method='developer-id', signingStyle='automatic', teamID=team, destination='export')
pathlib.Path(options).write_bytes(plistlib.dumps(export))
PY
        auth=()
        if [[ -n ${ASC_KEY_PATH:-} ]]; then
            auth=(-authenticationKeyPath "$ASC_KEY_PATH" -authenticationKeyID "${ASC_KEY_ID:?}" -authenticationKeyIssuerID "${ASC_ISSUER_ID:?}")
        fi
        xcodebuild -exportArchive -archivePath "$archive" -exportPath "$stage/export" \
            -exportOptionsPlist "$stage/export.plist" -allowProvisioningUpdates ${auth[@]+"${auth[@]}"}
        app=$stage/export/"$name.app"
    fi
    verify "$app"
else
    verify "$app"
    notary() {
        xcrun notarytool "$@" --key "${ASC_KEY_PATH:?}" --key-id "${ASC_KEY_ID:?}" --issuer "${ASC_ISSUER_ID:?}"
    }
    id=${3:-}
    if [[ -z $id ]]; then
        notary submit "$2" --no-wait -f json > "$stage/receipt.json"
        id=$(plutil -extract id raw "$stage/receipt.json")
    fi
    echo "Submission $id. To resume, append this ID to the submit command."
    notary wait "$id" --timeout 20m -f json > "$stage/status.json" || {
        notary info "$id" -f json > "$stage/status.json"
    }
    status=$(plutil -extract status raw "$stage/status.json")
    echo "$status"
    if [[ $status != Accepted ]]; then
        if [[ $status != 'In Progress' ]]; then notary log "$id"; fi
        exit 1
    fi
    xcrun stapler staple "$app"
fi

ditto -c -k --keepParent "$app" "$stage/result.zip"
ditto -xk "$stage/result.zip" "$stage/check"
final=$stage/check/"$name.app"
verify "$final"
if [[ $1 == submit ]]; then
    xcrun stapler validate "$final"
    spctl --assess --type execute --verbose=2 "$final"
fi
mv "$stage/result.zip" "$output"
shasum -a 256 "$output"
