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

  Scenario: One choice for an ignored scratch folder
    Given a repository rule ignores a folder containing only verified scratch output
    When I request Squeaky Clean
    Then I can select the entire folder in one step
    And no member is listed separately

  Scenario: Keep a mixed ignored folder intact
    Given a repository rule ignores a folder containing a build log and personal notes
    When I request Squeaky Clean
    Then I see one reason why the folder is excluded
    And neither the log nor the notes can move
