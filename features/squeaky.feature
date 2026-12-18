Feature: Squeaky Clean exceptions
  As a developer
  I want ignored files reviewed separately
  So that personal and reference data remain protected

  Scenario: Personal rules
    Given personal excludes hide local files
    When the developer requests Squeaky Clean choices
    Then those files are excluded from the choices

  Scenario: Tracked content
    Given a repository ignore rule also matches tracked content
    When the developer confirms a reviewed ignored file
    Then tracked content stays in place

  Scenario: Reference checkout
    Given a hidden reference checkout contains unique work
    When the developer inspects Squeaky Clean choices
    Then the reference checkout remains blocked
