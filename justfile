# List available recipes
default:
    @just --list

# Build doc/build/design.pdf from doc/design.tex with Tectonic
pdf:
    mkdir -p doc/build
    tectonic -X compile doc/design.tex --synctex --keep-logs --outdir doc/build -Z shell-escape

# Remove LaTeX build output
clean-pdf:
    rm -rf doc/build
